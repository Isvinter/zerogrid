# Übergabe UI-Runde, Meilenstein 4 (Trail) an den Mac

Stand: 2026-12-08 · Branch `feature/ui-trail` (von `main`) · Plan
`docs/superpowers/plans/2026-12-08-ui-runde-meilenstein-4-trail.md` · Entwurf
`docs/superpowers/specs/2026-12-07-ui-runde-design.md` (Abschnitt 4 und „Beim Planen von
Meilenstein 4 ergänzt“)

Meilenstein 4 ist erst fertig, wenn Trail auf dem Mac gebaut ist, seine Tests laufen und die
Prüfliste unten am iPhone durch ist. Gemerged wird erst danach.

**Wichtig: Der Swift-Code von Trail wurde unter Linux geschrieben und nie gebaut.** Kein
Swift-Test lief, nichts davon wurde je gestartet. Übersetzungsfehler sind zu erwarten: beheben
und jede Korrektur notieren (Datei, Zeile, was geändert wurde). **Der Rust-Kern hat sich
geändert** (neu ist `trip_status`), und die Swift-Anbindung dazu entsteht erst auf dem Mac. Deshalb
zuerst `apps/trail/scripts/build-core.sh`, danach `apps/trail/scripts/test.sh`.

## Vorbereitung

- **Xcode 16 oder neuer ist nötig.** Der Code benutzt die Namen
  `AVCaptureSession.runtimeErrorNotification` und `AVCaptureSession.didStartRunningNotification`
  und `@preconcurrency` vor einem Delegate-Protokoll (wie `Map/MapView.swift` es schon vorher
  tat). Mit einem älteren Xcode bräuchte es die älteren Schreibweisen
  `.AVCaptureSessionRuntimeError` und `.AVCaptureSessionDidStartRunning`.
- **Nur Trail und der Kern ändern sich.** Server, Base und Sky bleiben, wie sie auf `main` sind;
  nichts davon muss neu gebaut oder neu gestartet werden.
- **Keine Migration.** Kein Schema, kein Protokoll und keine Datei ändern sich. Kopplung,
  Adressen, Konto, Regionen, Routen und Touren bleiben; ein Zurück auf `main` geht jederzeit.
  Neu gespeichert wird nur die Wahl der Kacheln (`trip.tiles`); die bisherigen Einstellungen
  behalten ihre Schlüssel.
- Das Repository ist öffentlich: in Fehlerberichten keine echten Namen, Adressen oder Schlüssel;
  als Beispielnamen `alex` und `kim`.

## Was unter Linux geprüft wurde und was nicht

**Geprüft (Linux):**

- **Der Kern:** `cargo fmt`, `cargo clippy` und `cargo test` für den ganzen Workspace, dazu die
  Tests für `trip_status` (Zähler bei Aufzeichnung und bei Führung, Tempo, Höhe, Rest bis zum
  Ziel).
- **Die Gestaltungswerte:** `python3 scripts/make-tokens.py --check`.
- **Die Schreibweise** jeder Swift-Datei von Trail mit `swiftc -parse` (ein Swift-6.4-Übersetzer
  ohne die Apple-Bibliotheken). Er findet Syntaxfehler, aber keine Typfehler und keine falschen
  Namen aus UIKit, SwiftUI, MapLibre oder AVFoundation.
- **Zwei Regeln ohne Apple-Bezug** (`HeadingCone`, die Rechnung der Zoomstufen in `CameraZoom`)
  wurden in einer Wegwerf-Datei mit den Werten aus dem Plan übersetzt und ausgeführt.
- **Die Kennungen** (`accessibilityIdentifier`): Jede Kennung, die der Plan nennt, kommt in der
  App vor. Jede Kennung, die ein UI-Test sucht, gibt es auch in der App; das hat ein Skript
  geprüft, das die Kennungen in den Testdateien mit denen im Code der App verglichen hat. Ein
  Test lief dafür nicht.

**Nicht geprüft, nur am Mac und auf dem iPhone möglich:**

- **Alles in Swift:** gebaut wurde nichts, kein Unit-Test und kein UI-Test lief. Die Tests sind
  geschrieben, aber nie gelaufen; auf grün ist hier nichts gesehen worden.
- **Alles Sichtbare:** das Aussehen des Blatts, der Kacheln, der Reiter und der Einstellungen,
  hell und dunkel, die Größe der Knöpfe mit Handschuh.
- **Kamera und Kompass:** die Aufnahmeansicht, Zoom, Frontkamera, Querformat, der Kegel am
  Standortpunkt. Der Simulator hat beides nur zum Teil.

## Was neu ist

- **Das Blatt** hat drei Stufen. Unten steht eine Zeile (zwei bei der Aufzeichnung) mit Profil,
  Führen, Rückgängig, Leeren und „Aufzeichnen“; die Stufe ist jetzt 132 pt hoch statt 112. Halb
  zeigt es „Unterwegs“ (sechs Kacheln, darunter Pause und Beenden) oder „Route“ (das, was bisher
  halb zu sehen war); ganz oben stehen vier Reiter: Routen, Touren, Karten, Einstellungen. Das
  große Höhenprofil der obersten Stufe gibt es nicht mehr; das Profil steht in der halben Stufe
  auf „Route“.
- **Karte:** oben die Suche, direkt darunter „Wegpunkte / Abschnitte“, rechts Standort und
  Kamera. Die Leiste Sommer/Winter mit Hell/Dunkel und den Reglern und das „…“-Menü gibt es nicht
  mehr; ihre Einstellungen stehen unter „Einstellungen“.
- **Aufzeichnung:** „Aufzeichnen“ steht im Blatt. Bei laufender Aufzeichnung liegt die Reihe
  **Foto · Sprachnotiz · Text** direkt über dem Blatt und wandert mit. „Drosseln bei Rast“ gibt es
  nur noch unter Einstellungen → Aufzeichnung.
- **Unterwegs-Daten:** sechs Kacheln aus dem Kern, einmal je Sekunde abgefragt. Auch eine Führung
  ohne Aufzeichnung füllt sie (die Zähler laufen ab Beginn der Führung). „Anpassen“ unter den
  Kacheln öffnet die Wahl: bis zu sechs, zum Sortieren ziehen. Zahlen folgen dem Format der App
  („1.284 m“, „7,30 km“).
- **Listen:** Ein Tipp auf eine Route oder Tour klappt die Zeile auf und zeigt die Aktionen
  (Laden, Umbenennen, Löschen; Ansehen, An Base senden, Löschen). Bei den Karten heißt es
  „Ausblenden“ / „Einblenden“ statt eines Schalters „Aktiv“. „Vom Desktop übernehmen“ heißt
  „Route von Base holen“.
- **Einstellungen:** eine Übersicht mit sieben Seiten (Konto, Verbindungen, Kartendarstellung,
  Navigation, Aufzeichnung, Unterwegs-Daten, Über ZeroGrid).
- **Standortpunkt** mit Kegel in Blickrichtung des iPhones, ohne den Genauigkeitskreis.
- **Kamera:** eine eigene Aufnahmeansicht, die nach jedem Foto offen bleibt; mit Zoomstufen, Wechsel
  zur Frontkamera und „Fertig“. Die englischen Texte „Use Photo“ und „Retake“ sind weg. Blitz und
  Live Photos gibt es in Trail nicht mehr.

## Schritte auf dem Mac

1. **Branch holen.** `git fetch`, `git checkout feature/ui-trail`.
2. **Den Kern bauen:** `apps/trail/scripts/build-core.sh`. Das erzeugt das XCFramework und die
   Swift-Anbindung (`apps/trail/Generated/`, die es unter Linux nicht gibt). Fehlt danach
   `tripStatus(nowMs:)` dort, ist das der erste Fehler, den es zu melden gilt.
3. **Projekt erzeugen:** `(cd apps/trail && xcodegen generate)`. Neue Swift-Dateien müssen nirgends
   eingetragen werden; `project.yml` nimmt alle Dateien unter den Quellordnern.
4. **Bauen und testen:** `apps/trail/scripts/test.sh`. Erst bauen lassen und die
   Übersetzungsfehler beheben (siehe den nächsten Abschnitt), dann sollen die Unit-Tests und
   die UI-Tests im Simulator grün sein. Einzelne Gruppen gehen mit
   `-only-testing:ZeroGridTrailTests/SheetLayoutTests` und ähnlich.
5. **Als Update auf das iPhone installieren,** über die vorhandene App von `main` (nicht
   vorher löschen: Prüfung 1 braucht die alten Daten).

## Worauf der erste Build am ehesten stößt

Unter Linux kann nur die Schreibweise geprüft werden, also sind das die Stellen, an denen eine
Übersetzung am ehesten scheitert. Wo etwas anderes nötig ist, steht in Klammern, was zu versuchen
ist.

- **MapLibre, Standortpunkt** (`Map/HeadingDot.swift`, `Map/MapView.swift`): Die Unterklasse von
  `MLNUserLocationAnnotationView` überschreibt
  `MLNUserLocationAnnotationView.init(reuseIdentifier:)` und `update()` und benutzt die
  Eigenschaft `mapView`. Fehlt der Initialisierer in dieser Form, meldet der Übersetzer es dort.
  Am wenigsten sicher ist `mapView`; gibt es sie so nicht, steht der Wert über
  `superview?.superview as? MLNMapView` zur Verfügung, oder die Karte reicht die Drehung von außen
  herein. Beim Drehen der Karte ruft `mapViewRegionIsChanging(_:)` den Kegel nach; heißt die
  Methode anders (`mapView(_:regionIsChangingWith:)`), kommt der Fehler dort.
- **`import CoreMedia`** in `Media/CaptureCamera.swift` (für `CMVideoDimensions`). Meldet der
  Übersetzer eine doppelte oder unbekannte Größe, ist es dort zu suchen.
- **`navigationDestination` mit einem `switch` über sieben Seiten** in
  `Settings/SettingsScreen.swift`. Meldet Swift „Ausdruck zu komplex“ oder verschiedene Typen,
  hilft es, jede Seite in `AnyView` zu stecken oder den `switch` in eine eigene Funktion mit
  `@ViewBuilder` auszulagern.
- **Die Zeile mit `editMode`** auf der Seite der Kacheln (`Settings/TripTilesPage.swift`):
  `.environment(\.editMode, .constant(.active))` soll das Sortieren und Anhaken gleichzeitig
  möglich machen. Reagieren die Zeilen nicht auf Tipps, wird der Tipp von `Button` verschluckt;
  dann statt des `Button` ein `onTapGesture` auf die Zeile setzen.
- **`if …, let` in einem `@ViewBuilder`** (`Sheet/TrailSheet.swift`, die Wahl zwischen Tour-Ansicht
  und Reitern): Bedingung und optionale Bindung in einer Zeile. Wenn Swift das nicht annimmt, in
  zwei verschachtelte `if` teilen.
- **`Button(action == .hide ? "Ausblenden" : "Einblenden")`** in `Regions/MapsTab.swift`: findet
  Swift den passenden Aufbau nicht, den Titel als `Text(…)` in der Schließung schreiben.
- **Der Auslöser der Kamera** (`Media/CaptureCamera.swift`): `maxPhotoDimensions`, die
  Beobachter für `AVCaptureSession.runtimeErrorNotification` und `didStartRunningNotification`.
  Falsche Schreibweisen aus dem Gedächtnis sind hier am ehesten. Mit einem Xcode älter als 16
  heißen die beiden Beobachter `.AVCaptureSessionRuntimeError` und
  `.AVCaptureSessionDidStartRunning`.
- **`ButtonStyle.Configuration`** in `Design/Components.swift` (Zeile 153): Findet der Übersetzer
  den Typ unter diesem Namen nicht, heißt er `ButtonStyleConfiguration`.

## Beim ersten Lauf der UI-Tests im Blick behalten

- Das unsichtbare Element `sheet-step` trägt die Stufe des Blatts. Die UI-Tests müssen es finden;
  scheitern viele Tests gleich am Anfang, liegt es vermutlich daran.
- „Drosseln bei Rast“ (`rest-throttle`) ist eine Auswahl als Menü; der Test sucht sie als Knopf.
  Findet er sie nicht, ist dort der Typ des Elements zu ändern.
- „Beenden“ (`recording-stop`) kann in der halben Stufe unter dem Rand liegen; dann muss der Test
  erst scrollen.
- Ziehen die Tests das Blatt, kann es über die gewünschte Stufe hinausschießen.
- `testExpandedRowSurvivesRefresh` braucht eine Freigabe, die langsam genug ist; ist sie zu
  schnell, scheitert der Test, ohne dass die App falsch ist.

## Prüfliste am Gerät

Nach jedem Schritt das Ergebnis eintragen (bestanden / nicht bestanden / nicht geprüft und was zu
sehen war), in `docs/superpowers/plans/2026-12-08-ergebnis-ui-trail-mac.md`.

1. **Update über `main`: alles ist noch da.** Kopplung mit Base, Serveradresse, Konto, die
   Regionen (auch eine ausgeblendete), Routen, Touren, Hell/Dunkel, Relief, die Werte für die Rast
   und die Schalter der Navigation (Signalton, Mitteilung, Ansage). Zu finden sind sie jetzt unter
   „Einstellungen“.
   - Ergebnis:
2. **Karte.** Oben die Suche, direkt darunter „Wegpunkte / Abschnitte“, rechts Standort und Kamera.
   Nichts verdeckt die Notch oder den Griff des Blatts. Ziehe das Blatt ganz hoch und öffne die
   Suche: In beiden Fällen sind beide Reihen weg. Plane eine Route, die die Karte ins Bild rückt:
   Ihr Ende liegt frei über dem Blatt, nicht dahinter. Dasselbe gilt für einen Suchtreffer.
   Tippe in die Suche, sodass die Tastatur erscheint: Der Standort-Knopf rechts steht dann
   vermutlich über der Tastatur statt dahinter. Stört das oder ist es so recht?
   - Ergebnis:
3. **Aufzeichnung.** Starte sie aus dem Blatt. Foto · Sprachnotiz · Text liegen in der unteren und
   in der halben Stufe direkt über dem Blatt und wandern mit. Mit Handschuh sind sie gut zu
   treffen. Die Sprachnotiz geht halten oder mit Tippen und Tippen. Läuft eine Notiz, bleibt
   „Stopp“ erreichbar, auch wenn man das Blatt hochzieht. In der unteren Stufe liegt die Reihe
   ganz über dem Blatt, mit einer sichtbaren Lücke; das gilt besonders auf einem iPhone ohne
   Home-Taste, wo unten der Strich für die Gestensteuerung sitzt. In der halben Stufe: Sitzt die
   Reihe genau über dem Blatt, oder schwebt sie ein Stück darüber oder überdeckt es? (Die Höhe
   der halben Stufe ist geschätzt.) Liegen „Pause“ und „Beenden“ ohne Scrollen im Bild, oder
   stehen sie unter dem Rand der halben Stufe?
   - Ergebnis:
4. **Unterwegs-Daten.** (a) Beim Aufzeichnen: sechs Kacheln, die Werte sind plausibel gegen die
   Tour danach. (b) Bei Führung ohne Aufzeichnung: Der Zähler beginnt mit der Führung, „Noch bis
   Ziel“ und „Ankunft etwa“ stimmen mit der Führungsleiste überein. (c) Beides zugleich, mit dem
   Umschalter „Unterwegs | Route“. (d) „Anpassen“: eine Kachel abwählen, eine andere wählen,
   sortieren; die Auswahl bleibt nach einem Neustart. Fällt auf, dass sich das Blatt beim Starten
   der zweiten Sache unter dem Finger bewegt? (Es sollte nicht.) Die Zahlen sehen aus wie
   „1.284 m“ und „7,30 km“; wenn das anders sein soll, ist es eine Änderung in den
   Format-Hilfen der App.
   - Ergebnis:
5. **Untere Stufe.** Passt die Zeile mit Profil, Führen, Rückgängig, Leeren und Aufzeichnen auf
   das schmalste iPhone, das du hast? Der Entwurf lässt die Aufteilung am Gerät entscheiden;
   wenn es eng ist, wandern Rückgängig und Leeren in die halbe Stufe. Plane mit dem Blatt in der
   unteren Stufe eine Route, die nicht gelingt (etwa ein Wegpunkt mitten im Wasser): Oben auf der
   Karte steht ein roter Hinweis, der das erste misslungene Teilstück nennt, und das Teilstück ist
   in der Farbe für Fehler gezeichnet; wie viele Teilstücke fehlen, steht nur auf der Seite
   „Route“ der halben Stufe. Merkst du in der unteren Stufe, dass etwas nicht stimmt?
   - Ergebnis:
6. **Die Reiter.** Routen: aufklappen, Laden, Umbenennen, Löschen, Wischen. Touren: Ansehen, An
   Base senden, Löschen (mit Rückfrage; mit Konto sagt sie, dass die Tour auf allen Geräten
   gelöscht wird). Karten: Laden mit Fortschritt und Abbrechen, Aktualisieren, Ausblenden und
   Einblenden (Marke „ausgeblendet“, die Karte zeigt die Region nicht), Löschen; ohne Verbindung
   steht dort der Verweis. Eine aufgeklappte Zeile bleibt offen, während im Hintergrund Karten
   geladen oder abgefragt werden. Wählst du „Verbindungen öffnen“ aus einer geöffneten Tour
   heraus, zeigt das Blatt die Reiter; ziehst du es herunter, ist die Tour wieder da. Tippst du
   unter „Touren“ auf die Tour, die schon gewählt ist, zeigt das Blatt sie in der obersten Stufe.
   So ist es gebaut; fühlt es sich richtig an?
   - Ergebnis:
7. **Einstellungen.** Jede der sieben Seiten öffnet sich, jeder Regler wirkt und bleibt nach einem
   Neustart. Die Zurück-Taste oben links heißt „Einstellungen“. Eine Seite mit langer Liste (die
   der Kacheln) lässt sich scrollen, ohne dass das Blatt wegrutscht. Scanne einen Kopplungscode und
   einen Konto-Code: Beide landen auf der richtigen Seite. Öffnest du den Reiter
   „Einstellungen“ wieder, steht er auf der Seite, die zuletzt offen war, nicht auf der Übersicht.
   So ist es gebaut; fühlt es sich richtig an?
   - Ergebnis:
8. **Blickrichtung.** Der Kegel folgt dem Drehen des iPhones, auch bei gedrehter Karte. Neben
   einem Magneten oder ohne Kalibrierung verschwindet er. Im Hintergrund läuft kein Kompass (der
   Akku; ein Blick in die Akku-Nutzung nach einigen Minuten genügt). Er wird nicht vom
   24-pt-Feld des Punktes abgeschnitten, und er hat in der Farbe, die du für Hell/Dunkel gewählt
   hast, den Akzent. **Bekannt:** Im Querformat zeigt er 90° daneben; das ist ein späterer
   kleiner Fix und kein Fehler dieser Prüfung. Nach einer animierten Drehung der Karte soll der
   Kegel nicht ein Stück falsch stehen bleiben.
   - Ergebnis:
9. **Kamera.**
   - Mehrere Fotos hintereinander, Zoomstufen, Zwei-Finger-Zoom, Wechsel zur Frontkamera und
     zurück (das Foto von vorn ist nicht gespiegelt), „Fertig“; mit und ohne Aufzeichnung. Die
     Fotos liegen in der Tour, und wenn „Fotos auch in der Mediathek sichern“ an ist, genau
     einmal in der Mediathek.
   - **Das entscheidest du am Gerät: die Auflösung.** Die Kamera nimmt in der größten Größe,
     die das iPhone anbietet. Auf Pro-Modellen sind das **48 Megapixel**: 10 bis 20 MB je Foto und
     ein spürbar langsamerer Auslöser. Für Tourenfotos reichen oft 12 Megapixel. Probiere drei, vier
     Fotos hintereinander: Wenn der Auslöser zu träge ist oder die Touren zu groß werden, sag es,
     dann wird auf eine kleinere Größe begrenzt. Ob es bei der vollen Auflösung bleibt, ist deine
     Entscheidung.
   - **Querformat:** Die Aufnahmeansicht dreht sich mit dem iPhone (der Plan sagte Hochformat).
     Prüfe, dass Auslöser, „Fertig“, Zähler, Zoomstufen und der Wechselknopf im Querformat gut
     liegen und das gespeicherte Foto richtig herum ist.
   - Schließe die Kamera, während ein Foto noch gespeichert wird: Das Foto geht nicht verloren.
   - Bei laufender Aufzeichnung drei Fotos schnell hintereinander, dann sofort „Fertig“ und
     gleich danach „Beenden“: Alle drei Fotos liegen in der Tour.
   - Ein Foto im Querformat liegt in der Tour und in der Mediathek richtig herum, **auch mit
     eingeschalteter Ausrichtungssperre.** Die App liest die Lage des iPhones, und die wird bei
     eingeschalteter Sperre vielleicht nicht nachgeführt.
   - Stockt der Auslöser bei einer schnellen Folge in voller Auflösung?
   - Ein Anruf kommt, oder eine andere App nimmt sich die Kamera, während sie in Trail offen ist:
     Was zeigt Trail, und geht es danach weiter?
   - Ein gesperrter Auslöser (solange die Kamera noch nicht läuft) ist nicht abgedunkelt. Fällt
     das auf, oder ist es klar genug?
   - Auf einem iPhone mit 48 Megapixeln: von hinten nach vorn und wieder zurück wechseln; es darf
     nicht abstürzen.
   - Ist die Kamera gesperrt (zum Beispiel Zugriff verweigert), steht „Die Kamera lässt sich
     nicht starten.“ da, und „Fertig“ geht trotzdem.
   - Ergebnis:
10. **Hell und dunkel.** In beiden Darstellungen ist alles lesbar, dunkel ist reines Schwarz mit
    dünnem Rand. In dunkel sind die Knöpfe und Kacheln als solche zu erkennen (nicht schwarz auf
    schwarz). Eine zweite Person, die Trail nicht kennt, bedient Karte, Aufzeichnung und Touren ohne Erklärung.
    - Ergebnis:

## Danach

Funde und Korrekturen in `docs/superpowers/plans/2026-12-08-ergebnis-ui-trail-mac.md` schreiben
(Muster: `2026-12-07-ergebnis-ui-sky-mac.md`), committen und pushen. Gemerged wird auf dem
Linux-Rechner, nachdem die Prüfliste durch ist.
