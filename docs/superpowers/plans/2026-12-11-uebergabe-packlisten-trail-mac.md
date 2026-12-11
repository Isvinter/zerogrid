# Übergabe Packlisten, Meilenstein 4 (Trail) an den Mac

Stand: 2026-12-11 · Branch `feature/packlisten-4` (von `main`) · Plan
`docs/superpowers/plans/2026-12-11-packlisten-meilenstein-4-trail.md` · Entwurf
`docs/superpowers/specs/2026-12-11-packlisten-design.md`

Meilenstein 4 ist erst fertig, wenn Trail auf dem Mac gebaut ist, seine Tests laufen und die
Prüfliste unten am iPhone durch ist. Gemerged wird erst danach.

**Wichtig: Der Swift-Code von Trail wurde unter Linux geschrieben und nie gebaut.** Kein
Swift-Test lief in Xcode, keine Seite wurde je angesehen. Übersetzungsfehler sind zu erwarten:
beheben und jede Korrektur notieren (Datei, Zeile, was geändert wurde). **Der Rust-Kern und seine
Schnittstelle zu Swift haben sich geändert**, und die Swift-Anbindung dazu entsteht erst auf dem
Mac. Deshalb zuerst `apps/trail/scripts/build-core.sh`, danach `apps/trail/scripts/test.sh`.

## Vorbereitung

- **Das ist der erste Trail-Build seit Meilenstein 1 der Packlisten.** Beim ersten Start hebt
  die App die Datenbank des iPhones auf **Schema 14** (nur neue Tabellen für Gegenstände, Module
  und Packlisten; Meilenstein 1 hat es in Base eingeführt). **Ein älteres Trail kann sie danach
  nicht mehr öffnen.** Ein Zurück auf einen Build von vor Meilenstein 1 geht also nicht.
- **Abgleich-Stufe 4** (aus Meilenstein 3): In der ersten Runde nach dem Update holt Trail einmal
  alles vom Server neu, auch Gegenstände, Module und Packlisten, die Base schon hochgeladen hat.
  Die erste Runde kann deshalb etwas länger dauern.
- Ein Sichern in Base vorher ist nicht nötig: Dieser Meilenstein bringt kein neues Schema, nur
  das aus Meilenstein 1, und Base ist nicht betroffen.
- **Nur Trail und der Kern ändern sich.** Server, Base und Sky bleiben, wie sie auf `main` sind.
  Base nutzt dieselben Regeln des Abgleichs (siehe „Was neu ist“); seine Tests und Selbsttests
  liefen unter Linux grün.
- Das Repository ist öffentlich: in Fehlerberichten keine echten Namen, Adressen oder Schlüssel;
  als Beispielnamen `alex` und `kim`.

## Was unter Linux geprüft wurde und was nicht

Die Linux-Prüfungen liefen in Wegwerf-Ordnern außerhalb des Repositorys. Sie gehören nicht zum
Branch und sind später nicht mehr da; hier steht, was dort lief.

**Geprüft (Linux):**

- **Der Kern:** `cargo fmt`, `cargo clippy` und `cargo test` für den ganzen Workspace, dazu die
  neuen Tests in `crates/core-app` (Übersicht der Packlisten, zwei Lücken des Abgleichs),
  `crates/core-storage` und `crates/core-ffi/tests/pack.rs` (7 Fälle: Ausrüstung, Module und jeder
  Schritt einer Liste über die Schnittstelle, Fehlercodes, unbekannte Wörter, der neue Rückruf
  `onPackChanged`). Base: Rust-Tests, `node --test` und die Selbsttests `OUTDOOR_SELFTEST_GEAR` und
  `OUTDOOR_SELFTEST_PACK`. Ergebnisse: `cargo test --workspace` 2635 bestanden, 0 gescheitert,
  4 übersprungen; `cargo clippy --workspace --all-targets -- -D warnings` und `cargo fmt --check`
  ohne Befund; `node --test` 35 von 35; beide Selbsttests von Base (Ausrüstung, Packliste) ok;
  `swiftc -parse` über alle 153 Swift-Dateien von Trail ohne Ausgabe; die Swift-Unit-Tests unter
  Linux 44 von 44 (siehe unten).
- **Gegen die echte Anbindung:** Aus diesem Branch wurde unter Linux die Swift-Anbindung
  (`outdoor_core.swift`) erzeugt. Darin stehen alle 14 Records `Pack…`, `onPackChanged()` in
  `CoreListener`, das Feld `lists` in `UnsyncedInfo` und die 18 Methoden `pack…` von `CoreApp`.
- **Die reinen Swift-Dateien und der Controller** (`Pack/PackTexts.swift`, `Pack/PackInput.swift`,
  `Pack/PackController.swift`): mit Swift 6.4.2 im Sprachmodus Swift 5 gegen die echte Anbindung
  übersetzt und gegen die echte Linux-Bibliothek des Kerns gelinkt; die echten Testdateien
  `PackTextsTests` (16), `PackInputTests` (5) und `PackControllerTests` (23) liefen mit XCTest
  von Linux, 44 von 44 Fällen, ohne Warnungen, mehrfach hintereinander. Für den Controller gab es
  dazu eine Probe, in der jede Regel einzeln ausgebaut wurde und der zugehörige Test scheiterte.
  **Ersatz:** `Combine` (`ObservableObject`, `@Published`) war nur eine leere Attrappe; ob SwiftUI
  bei Änderungen neu zeichnet, ist damit nicht geprüft. Im Test ist der Kern durch eingespeiste
  Funktionen ersetzt; die Zuordnung zu den echten Methoden (`PackCalls(core:)`) ist übersetzt,
  aber nie aufgerufen. Die Texte rechnen Gewichte ohne `NumberFormatter`, es gibt also keinen
  Unterschied zwischen Apples und Linux' Formatierung.
- **Herausgelöste reine Teile** der Verdrahtung, einmal gegen die echte Anbindung übersetzt und
  mit einem kurzen Test (2 Fälle) gelaufen, danach wieder entfernt: `SheetTab` (die fünf Reiter
  in ihrer Reihenfolge), `SyncTexts`, `AccountTexts` (mit Gegenständen und Modulen), `PackEdit`,
  `PackFieldError`, `packGroups`, eine Klasse mit genau den `on…`-Methoden des `Listener` aus
  `CoreHost.swift` (sie erfüllt das echte `CoreListener`, auch mit `onPackChanged()`) und das
  Muster `CoreError.ClaimNeeded(let tours, let routes, let flights, let gear, let modules, _)`.
  Das zeigt, dass diese Zeilen zur Anbindung passen; die Dateien selbst sind nicht übersetzt.
- **Die Schreibweise** jeder Swift-Datei von Trail (153 Dateien) mit `swiftc -parse`. Er findet
  Syntaxfehler, aber keine Typfehler und keine falschen Namen aus SwiftUI, Combine oder XCTest.
- **Die Kennungen** (`accessibilityIdentifier`): Jede Kennung, die `PackUITests` sucht, und jede
  Kennung des Plans kommt in der App vor (per Skript im Code geprüft, ohne dass ein Test lief).
  Die Ausnahme ist gewollt: Der Knopf zum Streichen wird über seine Beschriftung „Streichen“
  gesucht, wie in `RoutesUITests`.
- **Durchsicht statt Übersetzen:** Ein Prüfer hat die SwiftUI-Dateien gegen die echten
  Definitionen (Anbindung, Controller, Bausteine aus `Design/`) gelesen und keinen Fehler
  gefunden. Das ist keine Übersetzung.

**Nie typgeprüft** (nur `swiftc -parse`):

- Die Seiten: `Pack/PackTab.swift`, `Pack/GearPages.swift`, `Pack/ModulePages.swift`,
  `Pack/PackListPage.swift`.
- Die geänderte Verdrahtung: `ZeroGridTrailApp.swift`, `Sheet/TrailSheet.swift`,
  `Sheet/SheetTabs.swift`, `Sheet/SheetModel.swift` (als Ganzes), `Map/MapScreen.swift`,
  `Plan/RoutesList.swift`, `Core/CoreHost.swift` und `Sync/SyncController.swift` (als Ganzes; ihr
  Combine- und Network-Teil hatte unter Linux keine echte Bibliothek).
- `Account/AccountController.swift` als Ganzes: Das Muster `ClaimNeeded` darin wurde schon in
  Meilenstein 1 und jetzt noch einmal geändert, ohne dass die Datei je übersetzt wurde.
- Die UI-Tests: `ZeroGridTrailUITests/PackUITests.swift` und die Änderung an `SheetHelpers.swift`.

**Nicht geprüft, nur am Mac und auf dem iPhone möglich:**

- **Alles, was für iOS gebaut wird:** gebaut wurde nichts. Kein XCTest in Xcode und keiner der
  drei UI-Tests lief. Die Tests sind geschrieben, aber unter Xcode nie gelaufen.
- **Alles Sichtbare:** Aussehen der Seiten, hell und dunkel, ob die fünf Reiter in die Leiste
  passen, die Tastatur über den Feldern.
- **Die Gesten der UI-Tests:** Wischen und dann der Knopf „Streichen“, Ziehen, um die Tastatur
  wegzunehmen (`dismissKeyboard`) und um Zeilen ins Bild zu holen (`reveal`). Keine davon lief je.
- **Das Zusammenspiel mit dem echten Kern und dem Abgleich** auf dem iPhone.

## Was neu ist

- **Der Reiter „Packen“** (`Pack/PackTab.swift`): der fünfte Reiter des Blatts, zwischen
  „Karten“ und „Einstellungen“ (Reihenfolge: Routen, Touren, Karten, Packen, Einstellungen). Oben
  die Packlisten des Kontos, je Route mit „3 von 28“; ohne Liste „Noch keine Packliste. Öffne eine
  über „Packliste“ an einer Route im Reiter Routen.“ Darunter „Ausrüstung“ (mit der Zahl der
  Gegenstände) und „Module“. Ohne Module erklärt ein Hinweis oben, dass zuerst Gegenstände und
  Module nötig sind. Herunterziehen liest neu.
- **Ausrüstung** (`Pack/GearPages.swift`): Gegenstände nach Kategorie, Formular mit Name,
  Kategorie (ein neuer beginnt mit der zuletzt gewählten, solange die App läuft), Gewicht in
  Gramm und „am Körper“; „Löschen“ mit Rückfrage, die die Module nennt.
- **Module** (`Pack/ModulePages.swift`): Liste mit Bedingungen, Zahl der Gegenstände, Gewicht und
  „ohne: …“; Formular mit Sportarten, Dauer, „Höhe ab … m“, „nur von Hand anhaken“ (sperrt die
  anderen), dem Hinweis „Ohne Bedingung ist das Modul in jeder Packliste dabei.“ und den
  Gegenständen zum Anhaken mit Anzahl. Ohne Gegenstände ist „Modul hinzufügen“ gesperrt, mit
  „Zur Ausrüstung“.
- **Die Packliste einer Route** (`Pack/PackListPage.swift`): im Reiter „Routen“ in der
  aufgeklappten Zeile **„Packliste“** (neben „Laden“), oder im Reiter „Packen“ über eine vorhandene
  Liste. Sportarten als Felder (die der Route mit einem kleinen Kartenzeichen), Dauer, Module,
  Gewicht, „ohne: …“, „n von m gepackt“, „Haken zurücksetzen“; die Gegenstände nach Kategorie,
  ein Tipp hakt ab, Wischen nach links (oder langes Drücken) bietet „Streichen“; „Gestrichene
  zeigen (n)“ mit „Zurückholen“; „Gegenstand hinzufügen“ mit Anzahl und „Neuen Gegenstand
  anlegen“; „Packliste entfernen“. Eine unlesbare oder neuere Liste zeigt nur den Hinweis und
  „Packliste entfernen“.
- **Alles rechnet der Kern:** Reihenfolge, Zähler, Gewicht, „ohne …“, jeder Haken und jede
  Prüfung einer Eingabe. Swift zeigt nur die letzte Antwort des Kerns.
- **Abgleich:** Nach einer Runde, die Gegenstände, Module oder Listen bringt, lesen die Seiten
  neu; ein offenes Formular behält das Getippte. Wurde sein Eintrag auf einem anderen Gerät
  gelöscht, schließt es sich mit „Dieser Gegenstand wurde auf einem anderen Gerät gelöscht.“ bzw.
  „Dieses Modul wurde auf einem anderen Gerät gelöscht.“ Verschwindet die Route der offenen
  Liste, schließt die Seite, und danach erscheint einmal „Die Route gibt es nicht mehr.“ Nach
  einem Kontowechsel zeigt der Reiter nichts vom alten Konto. Von Hand ist während eines
  Kontowechsels keine Packseite offen (sie liegen über dem Blatt mit „Einstellungen“); wäre doch
  eine offen, schließt der Controller sie ohne Meldung.
- **Kleine Änderungen daneben:** Die Rückfrage beim Abmelden nennt auch Gegenstände, Module und
  Packlisten, die noch nicht am Server sind; die Rückfrage, Einträge einem Konto zu geben, nennt
  Gegenstände und Module.
- **Im Kern:** die Übersicht aller Packlisten eines Kontos (`pack_lists`) und zwei Lücken des
  Abgleichs geschlossen: Eine Liste, die hier entfernt wurde, bevor sie je gesendet war, nimmt die
  Liste eines anderen Geräts für dieselbe Route an, statt für immer abzuweichen (das gilt auch für
  Gegenstände und Module); eine Liste wird erst gesendet, wenn ihre Route am Server ist.
- **An der Schnittstelle zu Swift** (`crates/core-ffi/src/pack.rs`): 14 Records und 18 Methoden
  `pack…`. `CoreListener` hat die neue Pflicht-Methode **`onPackChanged()`**, `UnsyncedInfo` das
  neue Feld **`lists`**.
- **Neue Testdateien:** `ZeroGridTrailTests/PackTextsTests.swift` (16 Fälle),
  `PackInputTests.swift` (5), `PackControllerTests.swift` (23);
  `ZeroGridTrailUITests/PackUITests.swift` (`testEmptyTabLeadsToTheGear`,
  `testGearWithAnInvalidWeight`, `testPackingListOfARoute`).

**Entscheidungen auf dem Weg, die du kennen solltest:**

- Ein Gegenstand mit einer Kategorie, die Trail nicht kennt (etwa von einer neueren Version),
  steht ganz unten unter dem rohen Namen der Kategorie, statt zu verschwinden. Base blendet ihn
  aus.
- „Die Route gibt es nicht mehr.“ erscheint als Meldung, nachdem sich die Seite geschlossen hat
  (eine Zeile auf der Seite wäre im Reiter „Routen“ nicht zu sehen).
- „ohne: …“ zeigt höchstens drei Namen („ohne: a, b, c und 5 weitere“) und lässt sich in Trail
  nicht aufklappen.
- Eine neue Packliste beginnt man an der Route im Reiter „Routen“; der Reiter „Packen“ zeigt nur
  die Listen, die es schon gibt.
- Ein sehr schneller zweiter Tipp auf dieselbe Zeile, bevor der Kern geantwortet hat, kann
  wirkungslos bleiben: Die Zeile zeigt die letzte Antwort des Kerns, und beide Tipps schicken
  denselben Wert. So gewollt (Swift hält keine eigene Kopie); Tipps auf verschiedene Zeilen gehen
  nicht verloren.

**Bekannte Grenzen des Abgleichs** (zwei seltene Fälle, bewusst hingenommen):

1. Ein Eintrag (Gegenstand, Modul oder Liste) wurde gesendet, die Antwort des Servers ging
   verloren, und man löscht ihn vor der nächsten guten Runde: Er kommt wieder.
2. Zwei Geräte haben ohne Netz eine Liste für dieselbe Route begonnen; die neuere dieses Geräts
   hat beim Holen gewonnen, aber ihr Senden scheiterte, und dann entfernt man die Liste hier: Die
   Geräte zeigen Verschiedenes, bis das andere Gerät seine Liste ändert.

**Bekannte Grenze beim Kontowechsel:** Ein Speichern eines Gegenstands oder Moduls, das beim
Wechsel des Kontos noch läuft, könnte im neuen Konto landen. Von Hand lässt sich das nicht
herbeiführen, weil die Seiten geschlossen sind, bevor man die Einstellungen des Kontos erreicht.
Sauber behoben wäre es, wenn der Kern jeden Aufruf an ein Konto bindet.

## Schritte auf dem Mac

1. **Branch holen.** `git fetch`, `git checkout feature/packlisten-4`.
2. **Den Kern bauen:** `apps/trail/scripts/build-core.sh`. Das erzeugt das XCFramework und die
   Swift-Anbindung (`apps/trail/Generated/`) neu; **ohne diesen Schritt passt nichts zusammen**
   (`onPackChanged()`, `UnsyncedInfo.lists`). Fehlen danach die Typen `PackGear`, `PackListInfo`
   usw. oder die Methoden `packOverview()`, `packList(route:)` dort, ist das der erste Fehler,
   den es zu melden gilt.
3. **Projekt erzeugen:** `(cd apps/trail && xcodegen generate)`. Neue Swift-Dateien müssen nirgends
   eingetragen werden.
4. **Bauen und testen,** in dieser Reihenfolge, damit ein Fehler klein bleibt:
   1. `apps/trail/scripts/test.sh -only-testing:ZeroGridTrailTests/PackTextsTests`
   2. `apps/trail/scripts/test.sh -only-testing:ZeroGridTrailTests/PackInputTests`
   3. `apps/trail/scripts/test.sh -only-testing:ZeroGridTrailTests/PackControllerTests`
   4. `apps/trail/scripts/test.sh -only-testing:ZeroGridTrailUITests/PackUITests`
   5. `apps/trail/scripts/test.sh` (alles; die übrigen Tests sollen grün bleiben).

   Schon der erste Schritt baut die ganze App; die Übersetzungsfehler (siehe unten) kommen also
   dort. Erst sie beheben, dann weiter.
5. **Als Update auf das iPhone installieren,** über die vorhandene App (nicht vorher löschen).

## Worauf der erste Build am ehesten stößt

Wo etwas anderes nötig ist, steht in Klammern, was zu versuchen ist. Die Texte, die Eingaben und
der Controller sind gegen die echte Anbindung übersetzt (siehe oben); die ersten Fehler sind in
den nie typgeprüften Dateien zu erwarten: Typfehler in den SwiftUI-Seiten und der Verdrahtung.

- **`Account/AccountController.swift`, das Muster `ClaimNeeded`:**
  `case .failure(CoreError.ClaimNeeded(let tours, let routes, let flights, let gear, let modules, _))`.
  Ein herausgelöster Teil passte zur Anbindung unter Linux, die Datei selbst wurde nie übersetzt.
  Meldet Xcode hier einen Fehler, die Felder in der Reihenfolge der erzeugten Anbindung
  (`apps/trail/Generated/outdoor_core.swift`, `case ClaimNeeded`) binden.
- **`Core/CoreHost.swift`:** `onPackChanged()` im `Listener` und der neue
  `PassthroughSubject<Void, Never>` mit `send()`; in `Sync/SyncController.swift`
  `pack.sink { [weak self] _ in … }`. Gewöhnliches Combine, aber unter Linux nur mit Attrappe.
- **`.refreshable { await MainActor.run { pack.refresh() } }`** in `PackTab`, `GearList` und
  `ModuleList`: Der Abschluss hält die Ansicht fest. Im Sprachmodus Swift 5 sollte das gehen;
  neuere SDKs warnen vielleicht.
- **`ForEach(…, id: \.category)` und `ForEach(group.entries, id: \.entry.id)`:** Schlüsselpfade
  in benannte Tupel. Als einzelne `KeyPath` übersetzen sie unter Linux, in der Typableitung von
  `ForEach` nicht geprüft. (Falls nicht: `enumerated()` und `id: \.offset`, oder eine kleine
  `struct` statt des Tupels.)
- **Die Formulare** (`GearForm`, `ModuleForm`): `init` setzt ein `@ObservedObject`
  (`self.pack = pack`, wie in `StatsView`), Blöcke `Task { @MainActor in … }` setzen `@State` und
  rufen `dismiss()`. `GearMemory` ist `@MainActor` und wird erst in `onAppear` gelesen.
- **Große `@ViewBuilder`-Körper** (`PackListPage.content` und `choices`,
  `ModuleForm.conditions`): Sie können „unable to type-check this expression in reasonable time“
  auslösen. (Dann einen Teil in eine eigene Funktion oder Ansicht ziehen.)
- **`PackPresenter`** in `Pack/PackTab.swift`, angehängt in `Sheet/TrailSheet.swift`: ein
  `.sheet(item: $page, onDismiss: dismissed)` mit einer Methode als `onDismiss` für alle Seiten
  (Liste, Ausrüstung, Module) und `.alert(PackTexts.routeGone, isPresented:) { Button("OK",
  role: .cancel) {} }`. Öffnet sich eine Seite nicht oder erscheint ein anderes Blatt, ist das die
  erste Stelle, die anzusehen ist (Muster wie bei den Medien und der Statistik).
- **Gespeicherte Abschlüsse** (`openPackList`, `showPack` in `SheetTabs.swift`,
  `TrailSheet.swift`), die `@MainActor`-Methoden rufen; die App macht dasselbe schon mit
  `plan.onLoaded`.
- **`PackController`** (`@MainActor`, `ObservableObject`) wechselt mit `DispatchQueue.main.async`
  von seiner eigenen Warteschlange zurück, wie `PlanController`. Ob Apples Übersetzer das ohne
  Warnung zu `Sendable` oder Main-Actor annimmt, war nur unter Xcode zu klären. Meldet Swift
  etwas, im Controller notieren und nur so viel ändern, wie nötig ist (die Sprachstufe des
  Projekts ist Swift 5).

## Beim ersten Lauf der UI-Tests im Blick behalten

- **Streichen:** Der Test wischt die Zeile nach links und tippt dann den Knopf mit der
  Beschriftung „Streichen“ (nicht seine Kennung). Erscheint der Knopf nicht, zuerst prüfen, ob die
  Wischaktion am Gerät selbst geht (Prüfliste unten).
- **Tastatur und Zeilen unter dem Rand:** `dismissKeyboard()` zieht die Liste ein Stück nach oben
  und wartet, bis die Tastatur weg ist; `reveal(_:towardTop:)` zieht bis zu achtmal, bis das
  Element sichtbar und antippbar ist. Im Modulformular holt `reveal(…, towardTop: true)` die
  Sportarten nach unten ins Bild; dieser Zug nach unten **könnte das Formular als Blatt mit nach
  unten ziehen** und schließen. Passiert das, den Zug kürzer machen oder vorher bis ganz nach oben
  rollen.
- **Tippen in Felder:** `type(_:into:replacing:)` tippt an das rechte Ende des Felds (bei 97 %
  der Breite), damit der Cursor hinter dem Text steht; `flip(_:)` tippt den Schalter eines
  `Toggle` (bei 93 % der Breite), nicht seine Beschriftung. Liegt der Schalter anders, sind diese
  Werte anzupassen, nicht die App.
- `testPackingListOfARoute` plant zwei Punkte mit dem Profil „Skitour (manuell)“ (gerade Linien,
  wie die Tests der Routen), die Route bringt also keine Sportart; der Test hakt MTB selbst an.
  Er erwartet „0 von 2 gepackt“ und „ohne: Pumpe“, nach dem Abhaken „1 von 2 gepackt“, nach
  „Haken zurücksetzen“ im Reiter „0 von 3“; danach öffnet er die Liste aus dem Reiter, hakt ab
  („1 von 3 gepackt“), entfernt sie, und am Ende zeigt der Reiter keine Liste mehr.
- Eine Prüfung `XCTAssertFalse(… .exists)` kann auch dann bestehen, wenn das Element nur außerhalb
  des Bilds liegt; sie belegt allein nicht viel.

## Prüfliste am Gerät

Nach jedem Schritt das Ergebnis eintragen (bestanden / nicht bestanden / nicht geprüft und was zu
sehen war), in `docs/superpowers/plans/2026-12-11-ergebnis-packlisten-trail-mac.md`.

1. **Update und Schema.** Trail über die vorhandene App spielen; sie startet, Kopplung, Konto,
   Regionen, Routen und Touren sind noch da. (Danach kann keine ältere Trail-Version die
   Datenbank mehr öffnen.)
   - Ergebnis:
2. **Fünf Reiter.** Ganz hochgezogen stehen Routen, Touren, Karten, Packen, Einstellungen in der
   Leiste; alle fünf Wörter passen, auch „Einstellungen“ (das längste), ohne abgeschnitten oder
   umgebrochen zu sein. Auf einem kleinen iPhone (SE oder mini), wenn zur Hand, ebenso.
   - Ergebnis:
3. **Erster Abgleich.** Mit Konto erscheinen nach der ersten Runde die Gegenstände, Module und
   Packlisten aus Base im Reiter „Packen“.
   - Ergebnis:
4. **Leeres Konto** (nur Testkonto, etwa `kim`): Der Reiter erklärt, was zuerst zu tun ist, und
   führt zur Ausrüstung; „Modul hinzufügen“ ist ohne Gegenstände gesperrt. Keine Seite ist leer.
   - Ergebnis:
5. **Gegenstand und Modul anlegen.** Ein Gegenstand mit Gewicht, einer ohne; ein Modul mit einer
   Sportart. Das Feld „Gewicht“ hat die Zifferntastatur (nur Gramm, ganze Zahlen). Dann beim
   Speichern prüfen: „0“; eine viel zu lange Zahl (zehn Ziffern oder mehr, aber auch „100001“);
   ein eingefügter Text wie „1,2 kg“. Jedes Mal bleibt das Formular offen, und unter dem Feld steht
   „Das Gewicht muss zwischen 1 g und 100 kg liegen.“ (derselbe Text wie in Base); „100000“ wird
   gespeichert und als „100,0 kg“ angezeigt.
   - Ergebnis:
6. **Tastatur über den Feldern.** In den Formularen (Gegenstand, Modul, Hinzufügen) verdeckt die
   Tastatur das Feld, in das man gerade tippt, nicht; Rollen der Liste nimmt sie weg.
   - Ergebnis:
7. **Packliste an einer Route.** „Routen“ → Route aufklappen → „Packliste“. Die Sportarten der
   Route sind an (mit Kartenzeichen), passende Module von selbst an; Gewicht, „ohne: …“ und
   „n von m gepackt“ stimmen mit Base überein (gleiches Konto, nach einer Runde).
   - Ergebnis:
8. **Schnell abhaken.** Viele Gegenstände rasch hintereinander antippen: Kein Haken geht
   verloren, die Anzeige springt nicht zurück, der Zähler stimmt. (Ein sehr schneller zweiter Tipp
   auf **dieselbe** Zeile kann wirkungslos bleiben, siehe oben; das ist kein Fehler.)
   - Ergebnis:
9. **Wischen zum Streichen.** Eine Zeile nach links wischen, „Streichen“: Sie verschwindet,
   „Gestrichene zeigen (1)“ holt sie mit „Zurückholen“ wieder. Langes Drücken bietet dasselbe.
   - Ergebnis:
10. **Hinzufügen, Zurücksetzen, Entfernen.** „Gegenstand hinzufügen“ mit Anzahl 2 („2 × …“,
    „von Hand“), „Neuen Gegenstand anlegen“; „Haken zurücksetzen“ und „Packliste entfernen“ mit
    ihren Rückfragen. Der Reiter „Packen“ zeigt danach den richtigen Stand bzw. die Liste nicht
    mehr.
    - Ergebnis:
11. **Hell und dunkel.** In beiden Darstellungen sind alle Seiten lesbar: Reiter, Ausrüstung,
    Module, Formulare, Packliste (auch die Felder der Sportarten im Zustand an und aus).
    Querformat wird nicht verlangt.
    - Ergebnis:
12. **Abgleich mit Base, Trail → Base.** In Trail abhaken, einen Gegenstand ändern und ein Modul
    anlegen; nach einer Runde zeigt Base dasselbe.
    - Ergebnis:
13. **Abgleich mit Base, Base → Trail.** In Base abhaken und einen Gegenstand umbenennen, während
    in Trail die Packliste offen ist und in einem zweiten Versuch ein Formular mit getipptem Text:
    Nach der Runde zeigt Trail die Änderung, das Getippte bleibt.
    - Ergebnis:
14. **Gelöscht auf dem anderen Gerät.** In Trail das Formular eines Gegenstands offen lassen und
    ihn in Base löschen: Nach der Runde schließt das Formular mit „Dieser Gegenstand wurde auf
    einem anderen Gerät gelöscht.“ Ebenso mit einem Modul.
    - Ergebnis:
15. **Route verschwindet.** Die Packliste einer Route in Trail offen lassen und die Route in Base
    löschen: Nach der Runde schließt die Seite, „Die Route gibt es nicht mehr.“ erscheint einmal,
    kein Fehler in Schleife; die Liste fehlt im Reiter „Packen“.
    - Ergebnis:
16. **Ohne Netz.** Mit Flugmodus: Reiter, Ausrüstung und Packliste gehen ganz (anlegen, abhaken,
    streichen). Wer jetzt „Abmelden“ antippt (und dann abbricht), sieht in der Rückfrage die
    Gegenstände, Module und Packlisten, die noch nicht am Server sind. Nach dem Abschalten des
    Flugmodus gleicht die nächste Runde ab, und Base zeigt den Stand.
    - Ergebnis:
17. **Konto wechseln** (nur mit einem Testkonto): den Reiter „Packen“ mit Listen ansehen →
    „Einstellungen“ → abmelden bzw. das Konto wechseln → zurück zu „Packen“: Nichts vom vorigen
    Konto ist zu sehen, auch nicht kurz. (Eine Packseite kann dabei nicht offen sein, sie liegt
    über dem Blatt mit „Einstellungen“; dass eine offene Seite beim Kontowechsel schließt, prüfen
    nur die Tests des Controllers.)
    - Ergebnis:

## Was bei einem Fehler zurückmelden

- **Beim Bauen:** die Meldung des Übersetzers mit Datei und Zeile, und was du geändert hast,
  damit es baut (oder dass du nicht weiterkamst).
- **Bei einem Test:** den Namen des Tests, die Zeile der gescheiterten Prüfung und ihre Meldung;
  bei UI-Tests, wenn möglich, das Bild aus dem Testbericht von Xcode (darauf keine echten Namen
  oder Adressen).
- **Am Gerät:** den Schritt der Prüfliste, was zu sehen war und was erwartet war; ein
  Bildschirmfoto hilft (ohne echte Namen oder Adressen; Beispielnamen `alex` und `kim`).
- **Beim Abgleich:** welche Seite (Base oder Trail) was zuletzt geändert hat, ob das Netz da war,
  und was die Anzeige des Abgleichs in den Einstellungen sagte.

## Danach

Funde und Korrekturen in `docs/superpowers/plans/2026-12-11-ergebnis-packlisten-trail-mac.md`
schreiben (Muster: `2026-12-10-ergebnis-statistik-trail-mac.md`), committen und pushen. Gemerged
wird auf dem Linux-Rechner, nachdem die Prüfliste durch ist.
