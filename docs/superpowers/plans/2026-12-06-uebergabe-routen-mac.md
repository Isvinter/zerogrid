# Übergabe Abgleich der Routen an den Mac (Task 7, Ende Meilenstein 3)

Stand: 2026-12-06 · Branch `feature/route-sync` (von `main`) · Plan
`docs/superpowers/plans/2026-12-06-routen-abgleich-meilenstein-3.md` · Entwurf
`docs/superpowers/specs/2026-12-04-konten-touren-abgleich-design.md` (Abschnitt „Beim Planen von
Meilenstein 3 ergänzt“)

Meilenstein 3 ist erst fertig, wenn Base und ein echtes iPhone Routen über den Server abgeglichen
haben und die Prüfliste unten durch ist. Gemerged wird erst danach.

## Vorbereitung

- **Der Server bleibt, wie er ist.** Für Routen braucht es kein neues Serverprogramm; der laufende
  Server muss weder neu gebaut noch neu gestartet werden. Sein Ordner `data` ändert sich nicht im
  Aufbau (es kommen nur Einträge der Art `route` und Dateien `plan` dazu).
- **Base aus diesem Branch bauen.** Routen wandern nur, wenn Base und Trail beide neu sind. Ein
  Base von `main` sieht die Routen von Trail nicht und schickt seine nicht.
- **Erst mit Kopien testen oder vorher sichern.** Entweder wie beim letzten Mal mit einer Kopie
  von `~/zerogrid-server` (Ordner `data`) und einer Kopie des Datenordners von Base testen, oder
  **vorher `~/zerogrid-server` und den Datenordner von Base sichern**. Der erste Abgleich mit
  Routen lädt alle Routen beider Geräte auf den Server, und Löschungen gehen danach an alle
  Geräte.
- **Ein Test mit Kopien braucht den iOS-Simulator oder ein Trail, dessen Daten weg dürfen. Das
  echte iPhone trifft nur den echten Server.** Die Daten von Trail lassen sich nicht kopieren,
  und das iPhone merkt sich, was es schon gesendet hat. Diese Merker gelten für den Server, an
  den es gesendet hat: Routen und Touren, die es nur an die Kopie geschickt hat, hält es für
  gesendet, und sie kämen nie am echten Server an. Nichts würde das anzeigen.
- **Das iPhone selbst hat keine Sicherung** außer einem Backup des ganzen Geräts. Migration 11
  lässt sich auf dem iPhone nicht zurücknehmen.
- **Migration 11 läuft beim ersten Start** des neuen Base und des neuen Trail. Sie ergänzt nur
  (eine Spalte für den Stand der Routen am Server); vorhandene Zeilen ändern sich nicht. Ein
  älteres Base oder Trail startet danach auf diesen Daten nicht mehr, deshalb die Sicherung.
- **Beim ersten Start holt jedes Gerät einmal alles neu.** Die erste Runde geht durch alle
  Einträge des Kontos; Dateien (Tracks, Fotos) werden dabei nicht neu geladen.
- **Eine früher mit „Vom Desktop übernehmen“ geholte Route holt ihren Plan beim ersten Abgleich
  einmal neu**, weil das Übernehmen den Text des Plans anders schreibt als Base. Es geht nichts
  verloren; es ist nur ein kleiner zusätzlicher Download je solcher Route.
- **Eine früher in Trail gelöschte Route, die in Base noch steht, kommt zurück** (Prüfung 3).
  Sie muss in Trail noch einmal gelöscht werden, wenn sie weg soll; dann ist sie auch in Base weg.
- **Umgekehrt genauso: Eine früher in Base gelöschte Route, die Trail noch hat, steht danach
  wieder in Base.** Mit vielen alten Routen in Base ist das die Richtung, die man eher sieht.
  Was weg soll, danach noch einmal löschen; dann ist es überall weg.
- **Kopien „… (Desktop)“ aus früheren Übernahmen sind eigene Routen** und erscheinen nach dem
  ersten Abgleich auch in Base, neben der Route, von der sie einmal kamen. Das sind keine
  doppelt übertragenen Routen.
- **Zweites Konto im selben Base:** Eine Route, die beide iPhones früher aus Base übernommen
  haben, bleibt in Base bei dem Konto, das sie zuerst abgeglichen hat, und erscheint in Base
  nicht für das zweite. Verloren geht nichts (sie bleibt auf dem zweiten iPhone und am Server);
  wie das einmal aussehen soll, wird später entschieden.
- Das Repository ist öffentlich: in Fehlerberichten keine echten Namen, Adressen oder Schlüssel;
  als Beispielnamen `alex` und `kim`.

## Was unter Linux nicht geprüft werden konnte

- **Swift wurde nie für iOS kompiliert.** Unter Linux gab es nur Ersatzprüfungen (Swift 6.4.2 für
  Linux, ohne SwiftUI, UIKit, Combine, Network und CoreLocation):
  - Die Bindings stammen aus dem Debug-Build von `core-ffi` unter Linux (Task 6, mit
    `uniffi-bindgen`, gleiche uniffi-Version wie am Mac) und bestehen `swiftc -typecheck` (Modul-Datei
    für den C-Teil ohne `use "Darwin"`). Die Namen in der Tabelle unten stammen daraus.
  - `Core/CoreHost.swift`, `Sync/SyncController.swift`, `Account/AccountController.swift`,
    `Plan/PlanController.swift` und `Plan/Format.swift` wurden zusammen mit den Bindings mit
    `swiftc -typecheck -swift-version 5 -strict-concurrency=complete` geprüft: ohne Fehler. Dafür
    standen Ersatz-Module bereit: `Combine`, `Network`, `os` (wie in Meilenstein 2) und neu
    `CoreLocation` (nur `CLLocationCoordinate2D`), dazu Ersatz für `RouteOverlay`,
    `MapController`, `SectionRef`, `RegionTexts`, `RemoteRouteTexts` und `profileNames`. Die neuen
    und geänderten Zeilen bringen keine Warnung; die fünf Warnungen, die bleiben, stehen genauso in
    der Fassung vor diesem Task (`store`, `importRemote`, `compute`).
  - `Plan/RoutesList.swift`, `Recording/TracksList.swift` und `ZeroGridTrailApp.swift` brauchen
    SwiftUI/UIKit und wurden nur mit `swiftc -parse` auf Syntax geprüft.

  **Ein Compilerfehler ist trotzdem möglich, am ehesten hier:**
  1. **`Core/CoreHost.swift`, `onRoutesChanged(routes:)`** von `CoreListener`: geprüft gegen die
     unter Linux erzeugten Bindings; weichen die Bindings vom Mac ab, zuerst hier. Ebenso in
     `PlanController.swift`: `plannedRoute()`, `SavedRoute.sync`, die neuen Signaturen
     `saveRoute(name:shown:)` und `saveRouteAsNew(name:shown:)` (beide `throws -> SavedRoute`)
     und der neue Fehlerfall `CoreError.PlanNotShown` (`catch CoreError.PlanNotShown` in `save`,
     `if case CoreError.PlanNotShown = error` in `PlanTexts.error`).
  2. **`Plan/RoutesList.swift`:** der neue Parameter `account: AccountController` von
     `RoutesList` (übergeben als `regions.account` in `SavedLists`) und das `HStack` aus Knopf und
     `SyncBadge` je Zeile mit `swipeActions` und `contextMenu` daran (nur geparst).
  3. **`Plan/PlanController.swift`:** die Closures mit `DispatchQueue.main.async { [weak self] in … }`
     in `refreshRoutes`, `handleRound`, `synced`, `settleRound` und `store`, die Closure `write`
     in `save` (geprüft nur mit dem Linux-Foundation, nicht mit dem SDK von iOS) und die Tupel
     `shownAt` und `heldSave`. `replacing` ist jetzt `@Published private(set)`.
  4. **`ZeroGridTrailApp.swift`:** `SyncController(…, routes: start.host.routesChanges)` und die
     Closures mit `[weak plan]`, darin `plan?.accountChanged()` (nur geparst).
- **`cargo check` für die iOS-Ziele lief in diesem Meilenstein nicht.** Die Änderungen in
  `core-app`, `core-storage`, `core-sync` und `core-ffi` werden mit `scripts/build-core.sh` am Mac
  zum ersten Mal für iOS übersetzt.
- **Laufzeit:** Ob der Hinweis zur richtigen Zeit erscheint und die Karte dabei stehen bleibt,
  zeigt erst das Gerät (Prüfungen 7 bis 9, 13 und 14).

## Was neu ist

### Swift (geändert)

- **`Core/CoreHost.swift`:** die neue Methode `onRoutesChanged(routes:)` des Listeners; sie reicht
  die Kennungen wie `onToursChanged` mit `DispatchQueue.main.async` weiter (`routesChanges`).
- **`Sync/SyncController.swift`:** nimmt `routes` entgegen und meldet sie über `onRoutesChanged`.
  Neu in `SyncTexts`: „Diese Route wurde auf einem anderen Gerät geändert. „Speichern“ legt deine
  Fassung als neue Route an.“ und „Diese Route wurde auf einem anderen Gerät gelöscht.“
- **`ZeroGridTrailApp.swift`:** verbindet `onRoutesChanged` mit `PlanController.routesSynced`; nach
  jeder Runde und nach jeder Änderung am Konto liest der Planer die Liste der Routen neu
  (`refreshRoutes`, beim Konto über `accountChanged`), damit die Zeichen stimmen.
- **`Plan/PlanController.swift`:** `routesSynced(ids)` liest nach den Berechnungen, die noch
  laufen oder warten, die Routen, die geladene Route und den geplanten Plan des Kerns (nicht auf
  dem Hauptthread). Nennen die Kennungen die geladene Route:
  - Wurde seit dem Laden, Speichern oder letzten Folgen hier keine Berechnung angestoßen und hat
    der Kern die Route noch geladen: der Planer zeigt den neuen Plan (die Karte bleibt, wo sie ist).
  - Sonst (hier geändert, auch noch in Berechnung oder von Hand rückgängig gemacht; oder der Kern
    hat sie losgelassen, etwa weil eine Führung läuft, oder sie ist gelöscht): Hat der Kern sie
    noch geladen, wird sie losgelöst, und das, was auf dem Bildschirm steht, wird neu berechnet,
    damit der Kern genau das hält; hatte der Kern sie schon losgelassen, wird nichts neu
    berechnet (eine laufende Führung bleibt so unberührt). Den Plan liest Trail beim Kern erst,
    wenn es ihn zeigt; eine Änderung davor lässt der Kern die Route selbst loslassen. „Speichern“ legt dann eine neue Route
    an. Wegpunkte, Linie und eine laufende Führung bleiben unberührt. Der Hinweis erscheint einmal
    oben auf der Karte (wie die Fehler des Planers, Tippen schließt ihn); läuft gerade eine
    Berechnung, kommt er mit ihrer Antwort. Wird inzwischen eine neue Route begonnen oder eine
    andere geladen, entfällt er.
  - Wurde inzwischen eine andere Route geladen, gespeichert oder eine neue begonnen, ändert der
    Aufruf nur die Liste. Lädt Trail gerade eine Route oder übernimmt eine vom Desktop, wird das
    danach entschieden: zeigt das Laden nichts Eigenes (Fehler, Übernahme ohne Neuladen), wird die
    Route losgelöst.
  - **„Speichern“** gibt dem Kern mit, was der Bildschirm zeigt. Der Kern speichert nur, wenn
    sein geplanter Plan genau das ist; sonst schreibt er nichts (`PlanNotShown`), etwa weil eine
    Runde ihm einen neueren Plan dieser Route gegeben hat, den der Bildschirm noch nicht zeigt.
    Trail berechnet dann die Fassung des Bildschirms neu (der Kern lässt die Route dabei los)
    und speichert noch einmal. Landet sie so als neue Route, steht statt „Route gespeichert“
    der bleibende Hinweis „Diese Route wurde auf einem anderen Gerät geändert. Deine Fassung
    ist als neue Route gespeichert.“ (bzw. „… gelöscht. Deine Fassung …“). Lehnt der Kern auch
    das ab, kommt „Nicht gespeichert: Die Route hat sich beim Speichern geändert. Bitte noch
    einmal speichern“.
  - Solange eine Runde behandelt wird, die Routen übernommen hat (auch andere als die geladene),
    oder eine Route geladen bzw. vom Desktop übernommen wird, ist „Speichern“ aus. Ein schon im
    Namensdialog bestätigtes „Speichern“ wartet bis zum Ende der Runde. Hat die Runde die Route
    losgelöst, legt es eine neue Route an und sagt das („… Deine Fassung ist als neue Route
    gespeichert.“, auch nach „… gelöscht.“). Wurde inzwischen eine Route geladen oder vom
    Desktop übernommen, eine neue begonnen oder das Konto gewechselt, entfällt es: nichts wird
    geschrieben und nichts als gespeichert gemeldet. Während eines Ladens bestätigt, entfällt
    es ebenfalls. Runden werden eine nach der anderen behandelt.
- **`Plan/RoutesList.swift`:** jede Zeile zeigt das Zeichen ihres Abgleichs, dieselbe Ansicht
  `SyncBadge` wie bei den Touren, neben dem Knopf der Zeile (Haken „Am Server“, Pfeil „Wird hochgeladen“, „Dateien noch nicht
  vollständig“, „Abgleich fehlgeschlagen – siehe Konto“); ohne Konto keines. „Vom Desktop
  übernehmen“ steht nur da, solange kein Konto auf dem iPhone ist (Stand `no_account`).
- **`Recording/TracksList.swift`:** nur der Kommentar von `SyncBadge` (gilt jetzt auch für Routen).
- Unter „Konto“ gibt es keinen neuen Text: die Zeilen des Rückstands gelten auch für Routen.
  `Plan/PlanSheet.swift` musste nicht geändert werden.

### Kern und Base (unter Linux getestet)

Aufgaben 1 bis 6 dieses Meilensteins: Art `route` mit der Datei `plan` in `core-sync`,
Migration 11 in `core-storage`, die Runde und das Folgen des Planers in `core-app`, Base (Zeichen in
der Liste, Folgen und Loslösen im Planer, Hinweise), `core-ffi` (Aufrufe für Trail). `cargo test`
für den ganzen Workspace besteht unter Linux; der Selbsttest des Abgleichs in Base prüft Routen mit
einem zweiten Gerät.

### Namen in den Bindings

Nach `scripts/build-core.sh` muss `apps/trail/Generated/outdoor_core.swift` enthalten (so aus dem
Linux-Build erzeugt):

| Rust | Swift |
|---|---|
| `CoreListener::on_routes_changed(routes)` | `onRoutesChanged(routes: [String])` (neu, Pflicht) |
| `planned_route()` | `plannedRoute() -> PlanResult?` (neu) |
| `loaded_route_id()` | `loadedRouteId() -> String?` |
| `detach_planned_route()` | `detachPlannedRoute()` |
| `saved_routes()` | `savedRoutes() throws -> [SavedRoute]` |
| `SavedRoute.sync` | `sync: String` (`""`, `synced`, `waiting`, `incomplete`, `error`), letztes Feld |
| `save_route(name, shown)` | `saveRoute(name: String, shown: PlanInput) throws -> SavedRoute` (neuer Parameter `shown`) |
| `save_route_as_new(name, shown)` | `saveRouteAsNew(name: String, shown: PlanInput) throws -> SavedRoute` (neuer Parameter `shown`) |
| `CoreError::PlanNotShown` | `CoreError.PlanNotShown(message: String)` (neu) |

## Schritte auf dem Mac

1. **Branch holen, Kern bauen, Bindings neu erzeugen.** `git fetch`, `git checkout
   feature/route-sync`. Zur Sicherheit `cargo test -p core-sync -p core-storage -p core-app -p
   core-ffi`. Dann in `apps/trail`: `scripts/build-core.sh && xcodegen generate`. Scheitert
   `build-core.sh`: die Meldung wörtlich notieren.
2. **Base aus diesem Branch bauen** (`cargo build -p zerogrid-base` oder wie gewohnt) und mit der
   Kopie (oder nach der Sicherung) des Datenordners starten.
3. **Tests.** `scripts/test.sh` ganz (Unit- und UI-Tests). Die vorhandenen müssen weiter bestehen;
   ohne Konto darf sich nichts geändert haben (auch „Vom Desktop übernehmen“ ist ohne Konto da).
4. **Server:** der laufende, unverändert, oder ein Testserver mit einer Kopie von
   `~/zerogrid-server` (dann nur mit dem Simulator oder einem Wegwerf-Trail, siehe
   Vorbereitung). Base und Trail melden sich am selben Konto an (z. B. `alex`).

## Prüfliste

Nach jedem Schritt das Ergebnis eintragen (bestanden / nicht bestanden / nicht geprüft und was zu
sehen war).

1. Bauen auf dem Mac; was der Übersetzer meldet, zurückgeben.
   - Ergebnis: bau fehlerfrei / test grün
2. Nach dem ersten Start und einer Runde stehen alle Routen aus Base in Trail, jede Route einmal, mit Zeichen „am Server“; in Base stehen alle Routen aus Trail. Kopien „… (Desktop)“ aus früheren Übernahmen zählen als eigene Routen und stehen neben ihrer Vorlage; in Base früher gelöschte Routen, die Trail noch hatte, sind wieder da.
   - Ergebnis: alle routen aus base stehen in trail, früher gelöschte routen konnte nicht getestet werden da vorher keine routen gespeichert waren.
3. Eine Route, die früher in Trail gelöscht wurde und in Base noch besteht, ist in Base weiter da und in Trail wieder da.
   - Ergebnis: konnte nicht getestet werden da vorher keine routen gespeichert waren. (wie bei punkt 2)
4. In Base eine neue Route speichern → erscheint in Trail innerhalb von etwa einer Minute, lässt sich laden und führen.
   - Ergebnis: test grün
5. In Trail umbenennen → neuer Name in Base; in Trail löschen → in Base weg (nach dem Wechsel in „Planen“ oder von selbst).
   - Ergebnis: test grün
6. In Trail eine Route planen und speichern → in Base da, Plan gleich (Distanz, Höhenmeter, Etappen).
   - Ergebnis: test grün
7. Route in Trail geladen, nichts geändert; in Base anders speichern → Trail zeigt den neuen Verlauf.
   - Kein Hinweis; die Karte springt nicht.
   - Ergebnis: test grün
8. Route in Trail geladen und einen Punkt verschoben; in Base anders speichern → Hinweis in Trail, „Speichern“ legt eine zweite Route an, die aus Base ist unverändert.
   - Hinweis: „Diese Route wurde auf einem anderen Gerät geändert. „Speichern“ legt deine Fassung als neue Route an.“
   - Ergebnis: test grün
9. Führung läuft auf einer Route; in Base diese Route anders speichern → die Führung läuft unverändert weiter.
   - Hinweis erscheint, Führung unverändert (keine neue Ansage, keine neu gezeichnete Linie).
   - Ergebnis: Test grün
10. „Vom Desktop übernehmen“ fehlt, solange ein Konto auf dem Gerät ist, auch nach „Abmelden → Behalten“; nach „Abmelden → Vom iPhone löschen“ ist es wieder da.
    - Ergebnis: test grün
11. Flugmodus: Route umbenennen, Zeichen „wird hochgeladen“; Flugmodus aus → „am Server“.
    - Ergebnis: Test grün
12. „Konto entfernen“ in Trail nennt Routen nur, wenn welche nicht am Server sind.
    - Ergebnis: Test grün
13. **Speichern vor der Liste:** Route in Trail geladen; in Base anders speichern; in Trail innerhalb weniger Sekunden „Speichern“ tippen, bevor sich die Liste ändert → eine zweite Route mit dem Hinweis „Diese Route wurde auf einem anderen Gerät geändert. Deine Fassung ist als neue Route gespeichert.“, die Route aus Base unverändert.
    - Von Hand nur mit Glück zu treffen: Das Fenster liegt zwischen dem Holen der Änderung durch Trail und ihrer Anzeige (meist unter einer Sekunde). Speichert Trail, bevor seine Runde die Änderung geholt hat, ist das die spätere Änderung und gilt (wie bei Touren). Bitte notieren, was zu sehen war.
    - Ergebnis: mehrfach getestet, wenn ich in base eine in trail offene route in base umplane, speichere und dann in trail ebenfalls auf speichern tippe, führte immer dazu dass die in base vorgenommen änderung wieder rückgängig gemacht wird und base wie der die in route aus trail zeigt. Wenn ich eine in trail offenen route in base unter anderem namen speichere und sofort danach in trail auf „speichern“ tippe zeigt base später wieder den alten namen aus trail
14. **Änderung während der Berechnung:** Route in Trail geladen, einen Punkt verschieben und, während die Route noch berechnet wird oder gleich danach, in Base dieselbe Route anders speichern → der Hinweis erscheint, der Bildschirm behält die Fassung aus Trail (der verschobene Punkt), „Speichern“ legt eine neue Route an, die aus Base bleibt unverändert.
    - Auch: dieselbe Route in Base löschen, während sie in Trail geladen ist → „Diese Route wurde auf einem anderen Gerät gelöscht.“, die Wegpunkte bleiben.
    - Ergebnis: Tests grün (punkt in route verschieben oder in base löschen, meldung kommt)
15. **Fehler als Liste zurück nach Linux**, mit Schritt, erwartetem und tatsächlichem Verhalten,
    und jede Korrektur am Swift-Code.
    - Ergebnis: Es gab keine Fehler beim Compiling auf dem Mac.

## Offene Punkte, die nur das Gerät beantwortet

- **Wann die Zeichen wechseln:** Die Liste der Routen liest sich nach jeder Runde neu. Ein Zeichen
  kann bis zum Ende der laufenden Runde „Wird hochgeladen“ zeigen.
- **Neue Regionen zählen als Änderung:** Wird während eine Route geladen ist eine Region
  installiert, rechnet der Planer die Route neu; kommt danach eine Änderung aus Base, wird die
  Route losgelöst statt ihr zu folgen. Im Zweifel eine zweite Route, nie ein überschriebener Plan.
- **Ein Speichern genau im Augenblick der Runde:** Hat eine Runde die geladene Route schon
  geändert, Trail das aber noch nicht gezeigt, lehnt der Kern das Speichern ab; Trail
  berechnet die Fassung des Bildschirms neu und speichert sie als zweite Route, die dann
  geladen ist (Haken), mit dem Hinweis „… Deine Fassung ist als neue Route gespeichert.“ Die
  Route aus Base bleibt unverändert. Ein im Namensdialog bestätigtes „Speichern“ während
  eines Ladens oder einer Übernahme vom Desktop wird nicht ausgeführt (der Knopf ist dann aus);
  dann einfach noch einmal speichern. Ein „Speichern“, das auf eine Runde gewartet hat, legt
  eine neue Route an, wenn die Runde die Route losgelöst hat (geändert oder gelöscht auf dem
  anderen Gerät), mit dem Hinweis „… Deine Fassung ist als neue Route gespeichert.“
- **Nach „Abmelden → Vom iPhone löschen“** liest der Planer die Liste neu; eine geladene Route,
  die dabei verschwunden ist, bleibt auf dem Bildschirm. Der Kern vergisst dabei nicht, welche
  Route geladen war (so schon seit Meilenstein 2). Was „Speichern“ danach tut, bitte einmal
  ansehen und notieren.
