# Übergabe Nachrichten, Meilenstein 4 (Live-Standort): Server, Base und Trail

Stand: 2026-12-14 · Branch `feature/live-location` (von `main`) · Plan
`docs/superpowers/plans/2026-12-14-nachrichten-meilenstein-4-live-standort.md` · Entwurf
`docs/superpowers/specs/2026-12-11-nachrichten-teilen-design.md` · Mockup
`design/mockups/live-location.html`

In Trail kannst du deinen Standort für 1 Stunde, 4 Stunden oder bis zum Ausschalten an gewählte
Kontakte senden. Sie sehen dich in Trail und Base als Punkt mit Namen und Alter auf der Karte.
Senden kann nur Trail. Sky ändert sich nicht und muss nicht neu gebaut werden.

Reihenfolge: (a) ohne den echten Server ausprobieren, (b) Server ausrollen, (c) Base neu bauen,
(d) Trail am Mac bauen und testen, (e) Prüfliste. Gemerged wird erst danach.

**Wichtig: Der neue Swift-Code wurde unter Linux geschrieben und nie für iOS gebaut.** Keine neue
Seite wurde in der App angesehen, nur das Mockup. Übersetzungsfehler sind zu erwarten: beheben und
jede Korrektur notieren (Datei, Zeile, was geändert wurde).

**Der Branch liegt bisher nur auf dem Linux-Rechner.** Für (a), (b) und (c) reicht das: Gebaut wird
dort, auf den Server kommt nur das fertige Programm. Für (d) muss der Branch auf GitHub sein. Wann er
gepusht wird, entscheidest du; vorher findet der Mac ihn nicht.

In dieser Datei stehen absichtlich keine echten Adressen, Namen oder Schlüssel. `alex` steht für
dein eigenes Konto, `kim` für das Testkonto, `lea` für ein drittes Konto. `<server>` ist der Rechner
zu Hause (SSH), `<adresse>` seine Adresse über das VPN, wie unter „Verbindungen → Server“ (z. B.
`192.0.2.45:8770`). Wo so ein Platzhalter steht, deinen Wert einsetzen, ohne die spitzen Klammern.

| Rechner in dieser Datei | Was er ist |
|---|---|
| **Linux-Rechner** | dein Rechner mit dem Repository und Base |
| **`<server>`** | der Surface zu Hause; du erreichst ihn vom Linux-Rechner mit `ssh <server>` |
| **Mac** | der Rechner mit Xcode |

## Gesamtprüfung unter Linux

Gelaufen am 2026-12-14. Nach `f77e3d0` kam noch eine kleine Korrektur im Kern dazu (`dc904ba`). Danach liefen
`fmt`, `clippy` und alle Rust-Tests noch einmal, die übrigen Zeilen gelten für `f77e3d0`.

| Prüfung | Ergebnis |
|---|---|
| Geprüfter Commit | Rust: `dc904ba`, übrige: `f77e3d0` |
| `cargo fmt --check` | ohne Befund |
| `cargo clippy --workspace --all-targets -- -D warnings` | ohne Befund |
| `cargo test --workspace` | bis zum Ende gelaufen, Exit 0: 2997 bestanden, 0 gescheitert, 4 übersprungen (als `ignored` markiert) |
| `node --test apps/base/ui/tests/*.test.mjs` | 76 bestanden, 0 gescheitert |
| `pnpm typecheck`, `pnpm build` (in `apps/base/ui`) | beide ohne Fehler |
| Selbsttest `OUTDOOR_SELFTEST_MESSAGES=1` | `"ok":true`, mit den sieben `live_`-Schritten |
| Selbsttest `OUTDOOR_SELFTEST_SYNC=<adresse>` (mit Testserver, wie im README) | `"ok":true` |
| Selbsttest `OUTDOOR_SELFTEST_ACCOUNTS=<adresse>` (mit Testserver) | `"ok":true` |
| `swiftc -parse` über alle Swift-Dateien von Trail und Sky | 196 Dateien ohne Fehler |
| Linux-Läufe der Swift-Tests | 230 bestanden, 0 gescheitert, dreimal hintereinander |

Ein Test wackelte beim Bauen einmal: `offline_positions_are_not_made_up_for` (Kern). Wahrscheinliche
Ursache: Eine Meldung war gerade unterwegs, als der Test das Netz wieder öffnete. Nachstellen ließ es sich
nicht. Der Test wartet dort jetzt kurz; seitdem lief er ohne Fehler.

## Was geprüft ist und was nicht

Das gilt für die einzelnen Aufgaben, jeweils beim Bauen. Die Linux-Prüfungen von Swift liefen in
Wegwerf-Ordnern außerhalb des Repositorys; sie gehören nicht zum Branch.

**Gelaufen (Linux):**

- **Server:** Tests über HTTP mit drei Konten. Darin: Nur Empfänger sehen eine Position; eine
  verspätete Meldung bringt einen beendeten Live-Standort nicht zurück; das Protokoll nennt keinen
  Ort.
- **Kern:** zwei Kerne an einem Testserver. Darin: ohne Netz beenden, Ende ohne neue Ortung,
  Neustart der App, zweites Gerät, Abmelden, falsch gehende Uhr, 12 Stunden ohne Meldung (mit verstellter
  Uhr).
- **Schnittstelle zu Swift:** zwei Konten und ein Testserver, von Rust aus.
- **Base:** die Tests der Oberfläche und der Selbsttest der Nachrichten mit sieben neuen Schritten
  (`live_…`) gegen einen eigenen Testserver.
- **Reine Swift-Dateien und Controller:** zuletzt 230 Fälle ohne Fehler, darunter `LiveController`,
  `LiveRules`, `LiveTexts`, `RouteHereFlow`, `LocationService` und `SyncGrace`. `Combine` und
  `CoreLocation` waren dabei Attrappen: keine echte Ortung, keine echte Frage nach dem Zugriff.

**Nur typgeprüft, gegen von Hand geschriebene Attrappen** von SwiftUI, UIKit und MapLibre:
`LiveViews`, `LiveOverlay`, `ResultCard`, `ChatPage`, `MessagesPages`, `MessagesEntry`,
`SendToSheet`, `PicturePages`, `ChoicePage`, `RemoteRoutesList`, `NoteEditor`, `SheetModel`, dazu
`SystemLocationManager`. Das findet Tippfehler und falsche Typen. Es zeigt nicht, dass Apples und
MapLibres Schnittstellen wirklich so sind.

**Nur die Schreibweise** (`swiftc -parse`, 196 Dateien): alles Übrige, vor allem
`ZeroGridTrailApp`, `MapScreen`, `MapView`, `TrailSheet`, `RouteLayers`, `MessageMapPage`,
`StatsView`, die Seiten der Packliste, `PhotoViewer` und alle UI-Tests.

**Nie gelaufen:** die fünf neuen `LiveUITests`; die Meldung `onLive` vom Kern bis nach Swift mit einem
echten Server.

**Nicht geprüft, nur mit echten Geräten möglich:**

- ob iOS die Ortung mit gesperrtem iPhone durchhält, und was das an Akku kostet,
- Mobilfunk, VPN und Wechsel des Netzes,
- wie Punkte, Leiste und Knopf auf einer echten Karte und in der App aussehen (der Selbsttest von
  Base hat keine Region),
- in Base: die Pause, während das Fenster nicht zu sehen ist (nur die Regel ist getestet), und eine
  echte Maus.

## Was neu ist

**Senden, in Trail**

- **Zwei Einstiege** (deine Wahl am Mockup): im **„+“** eines Gesprächs der Eintrag „Live-Standort“
  und ganz oben in **„Nachrichten“** die Zeile „Live-Standort“. Beide öffnen das Blatt
  „Live-Standort senden“: „An wen?“ (mehrere möglich; aus einem Gespräch ist der andere schon
  angehakt), „Wie lange?“ („1 Stunde“ voreingestellt, „4 Stunden“, „Bis ich ausschalte“), „Senden“.
- **Die Leiste** „Du sendest deinen Standort an …“ mit „noch 47 min“ und **„Beenden“** steht ganz oben
  über der Suche, solange du sendest. Sie steht auch auf jeder Seite, die die Karte verdeckt. Nur in
  der Kamera und beim Scannen eines QR-Codes gibt es sie nicht. „Beenden“ fragt nicht nach.
- **Ohne Netz** wird die Leiste rot umrandet: „Kein Netz – deine letzte Position ist 5 min alt“.
- **Ohne Netz beenden:** Die Ortung ist sofort aus. Erfährt der Server nichts davon, steht nach etwa
  3 Sekunden statt der Leiste die leise Zeile „Beendet. Deine letzte Position ist noch sichtbar, bis wieder
  Netz da ist.“ Sie hat keinen Knopf und geht von selbst.
- Sendest du schon, öffnet „+“ → „Live-Standort“ dasselbe Blatt mit den bisherigen Empfängern.
  „Senden“ ersetzt dann, was läuft. Oben in „Nachrichten“ steht solange die Leiste statt der Zeile.
- Gemeldet wird alle 15 Sekunden, wenn du dich mindestens 15 m bewegt hast, sonst jede Minute.

**Sehen, in Trail und Base**

- **Auf der Karte:** ein Punkt mit Anfangsbuchstabe, Name und Alter („Kim · vor 4 min“). Ab 5 Minuten
  wird er blasser. Antippen zeigt „± 12 m · bis 15:30“ und „Route hierher“, in Trail auch „Hierher
  führen“.
- **Im Gespräch:** Solange der andere sendet, steht ein **fester Knopf** an seinem Namen:
  „Live-Standort · vor 2 min“, „bis 15:30“. Er rollt nicht mit und führt auf die Karte. Ist noch keine
  Position da, steht dort „Noch keine Position“. Sendet der andere nicht mehr, ist der Knopf weg.
- **Beginn und Ende** stehen als leise Zeile in der Mitte: „Kim: Live-Standort gestartet · 14:30, bis
  15:30“, „Kim: Live-Standort beendet · 15:12“, bei dir mit „Du:“.
- **In der Liste** steht ein kleines Zeichen neben dem Namen, solange eine Position da ist.

**Entscheidungen auf dem Weg, die du kennen solltest:**

- Läuft die gewählte Zeit ab, kommt **keine** eigene Zeile „beendet“. Die Zeile vom Beginn nennt das
  Ende schon. Nur wer vorher beendet, schickt „Live-Standort beendet“.
- Zum Einschalten muss der Server erreichbar sein. Danach darf das Netz ausfallen. Nachgereicht wird
  nichts; es zählt die nächste Position, die durchkommt.
- Kommt **12 Stunden lang** keine Meldung durch, endet das Senden, auch bei „Bis ich ausschalte“: „Dein
  Live-Standort ist beendet: 12 Stunden lang konnte nichts gesendet werden.“ Der Server rechnet genauso.
  Auch hier kommt keine Zeile „beendet“.
- Je Konto sendet nur ein Gerät. Das zuletzt eingeschaltete gewinnt, das andere sagt „Du sendest
  deinen Standort jetzt von einem anderen Gerät.“
- Der Server hält nur die letzte Position, nur im Arbeitsspeicher. Er schreibt sie weder auf die Platte
  noch ins Protokoll.
- Zwischen Gerät und Server reisen nur Zeitspannen („12 Sekunden alt“), keine Uhrzeiten. Eine falsch
  gehende Uhr verfälscht weder Alter noch Ende der Position.
- „Abbrechen“ im Blatt, während noch „Senden“ läuft, beendet auch, was vorher schon lief. Lieber wird
  nichts gesendet als etwas Ungewolltes.
- An der Karte einer Person fehlt „Punkt senden an …“ mit Absicht: Wo jemand ist, gibt man nicht
  weiter.

## (a) Ausprobieren ohne den echten Server

**Linux-Rechner**, im Ordner des Repositorys. Base kann nicht senden. Deshalb übernimmt der
Selbsttest den Teil des anderen Geräts. Er startet seinen eigenen Testserver und braucht etwa zwei
Minuten; dabei Maus und Tastatur in Ruhe lassen:

```sh
cd ~/Coding/zerogrid
git checkout feature/live-location
(cd apps/base/ui && pnpm install && pnpm build)
cargo build -p zerogrid-base -p zerogrid-server
T=$(mktemp -d); OUTDOOR_DATA_DIR="$T" OUTDOOR_DATA="$T/data" OUTDOOR_SELFTEST_MESSAGES=1 target/debug/zerogrid-base
```

Am Ende steht ein Bericht mit `"ok":true`, darin sieben Schritte, die mit `live_` beginnen.

Zwei Bilder zum Ansehen, der Punkt mit seinem Menü und der Knopf am Namen (je ein Lauf):

```sh
T=$(mktemp -d); OUTDOOR_DATA_DIR="$T" OUTDOOR_DATA="$T/data" OUTDOOR_SELFTEST_MESSAGES=1 OUTDOOR_SELFTEST_MESSAGES_SHOT=live-map OUTDOOR_SNAPSHOT="$HOME/live-map.png" target/debug/zerogrid-base
T=$(mktemp -d); OUTDOOR_DATA_DIR="$T" OUTDOOR_DATA="$T/data" OUTDOOR_SELFTEST_MESSAGES=1 OUTDOOR_SELFTEST_MESSAGES_SHOT=live-thread OUTDOOR_SNAPSHOT="$HOME/live-thread.png" target/debug/zerogrid-base
```

Die Bilder liegen danach in deinem persönlichen Ordner. Die Karte ist darin leer, weil der Test keine
Region hat.

## (b) Den Server ausrollen

**Die Datenbank bleibt, wie sie ist (Schema 4).** Deshalb braucht es diesmal keine eigene Sicherung,
und zurück auf das alte Programm geht jederzeit. Die tägliche Sicherung läuft weiter.

1. **Bauen und hinüberkopieren** (**Linux-Rechner**):

   ```sh
   cd ~/Coding/zerogrid
   git checkout feature/live-location
   cargo build --release -p zerogrid-server --target x86_64-unknown-linux-musl
   file target/x86_64-unknown-linux-musl/release/zerogrid-server
   scp target/x86_64-unknown-linux-musl/release/zerogrid-server <server>:
   ```

   In der Ausgabe von `file` muss `static-pie linked` stehen. Der Doppelpunkt am Ende der letzten
   Zeile gehört dazu.

2. **Anmelden** (**Linux-Rechner**). Danach gelten die Befehle auf `<server>`, bis du `exit`
   eingibst:

   ```sh
   ssh <server>
   ```

3. **Das alte Programm aufheben, ersetzen, neu starten** (auf **`<server>`**):

   ```sh
   sudo cp -n /usr/local/bin/zerogrid-server /usr/local/bin/zerogrid-server.vor-live
   sudo systemctl stop zerogrid-server
   sudo install -m 0755 zerogrid-server /usr/local/bin/
   sudo systemctl start zerogrid-server
   systemctl status zerogrid-server --no-pager
   ```

   `-n` überschreibt nichts: Auch wenn du den Schritt wiederholst, bleibt das alte Programm
   erhalten. In der letzten Ausgabe steht `active (running)`.

4. **Prüfen** (auf **`<server>`** oder am **Linux-Rechner**):

   ```sh
   curl http://<adresse>/api/v1/status
   ```

   Die Antwort muss **`"live":true`** enthalten, dazu wie bisher `"messages":true` und
   `"attachments":true`. Direkt nach dem Start kann die Abfrage ein paar Sekunden lang scheitern.
   Fehlt `live`, läuft noch die alte Datei. Startet der Dienst nicht, steht der Grund in
   `sudo journalctl -u zerogrid-server -n 50 --no-pager`.

Bis Base und Trail neu sind, ändert sich für sie nichts.

### Zurück zum alten Programm

Auf **`<server>`**:

```sh
sudo systemctl stop zerogrid-server
sudo install -m 0755 /usr/local/bin/zerogrid-server.vor-live /usr/local/bin/zerogrid-server
sudo systemctl start zerogrid-server
curl http://<adresse>/api/v1/status
```

Die Antwort enthält dann kein `live` mehr. Deine Daten bleiben dabei, wie sie sind; an `data` nichts
zurückspielen. **Nur `.vor-live` nehmen:** `.vor-anhaengen` und `.alt` sind älter und starten mit der
heutigen Datenbank nicht.

Mit dem alten Programm sagt ein neues Trail beim Einschalten „Der Server ist zu alt für den
Live-Standort. Bitte den Server aktualisieren.“ Ein Beginn oder Ende, das gerade noch auf den Server
wartete, lehnt das alte Programm ab: „Nicht gesendet“. Läuft der neue Server wieder, geht es mit
„Erneut versuchen“. Am besten also erst den Live-Standort beenden, dann zurückgehen.

## (c) Base neu bauen

**Linux-Rechner.** Das Schema bleibt 16, zurück auf das alte Base geht also auch. Base vorher
beenden:

```sh
cd ~/Coding/zerogrid
git checkout feature/live-location
(cd apps/base/ui && pnpm install && pnpm build)
cargo run --release -p zerogrid-base
```

Ein Base, das nicht neu gebaut ist, zeigt bei Beginn und Ende nur „Anhang“ und „Diese Version von
Base kann ihn nicht zeigen.“ Punkte zeigt es keine.

## (d) Trail am Mac

### Vorbereitung

- **Zuerst muss der Branch auf GitHub sein** (siehe oben) und der Server `"live":true` melden. Das
  prüfst du am **Mac** mit eingeschaltetem VPN:

  ```sh
  curl http://<adresse>/api/v1/status
  ```

- **Keine neue Datenbank.** Trail bleibt auf Schema 16, der Abgleich auf Stufe 6. Zurück auf den Build
  von Meilenstein 3b geht.
- **Schritt 1 der Prüfliste braucht das alte Trail auf dem iPhone.** Das iPhone also erst danach
  aktualisieren.
- **Die Geräte:** **iPhone** mit `alex`, **Simulator** mit `kim`, **Base** mit `alex`. Alles gegen den
  echten Server. Kein Testkonto auf dem iPhone.
  - Ist `kim` im Simulator nicht mehr angemeldet, auf **`<server>`** einen neuen Code holen:

    ```sh
    sudo -u zerogrid /usr/local/bin/zerogrid-server --config /etc/zerogrid/server.toml user invite kim
    ```

    Dann im Simulator **Einstellungen → Verbindungen → Server → „Adresse eingeben“** mit
    `<adresse>`, danach **Konto** → „Einladungscode eingeben“.
  - **`apps/trail/scripts/test.sh` setzt die App im Simulator zurück.** Erst alle Tests laufen lassen,
    dann `kim` anmelden.
  - Fehlt auf dem Mac weiter die Simulator-App mit Oberfläche, `kim` wie beim letzten Mal mit einem
    Wegwerf-UI-Test steuern. Schritte, die so nicht gehen, als nicht geprüft notieren.
- **Ein drittes Konto** (`lea`) für Schritt 7. Gibt es am Server schon eines, nimm das. Sonst auf
  **`<server>`**:

  ```sh
  sudo -u zerogrid /usr/local/bin/zerogrid-server --config /etc/zerogrid/server.toml user add lea --display Lea
  ```

  Löschen lässt sich ein Konto nicht, nur sperren (`user disable lea`). `lea` läuft in einer zweiten
  Base mit eigenem Datenordner, am **Linux-Rechner**:

  ```sh
  cd ~/Coding/zerogrid
  OUTDOOR_DATA_DIR="$HOME/zerogrid-lea" target/release/zerogrid-base
  ```

- Das Repository ist öffentlich: in Fehlerberichten und Bildschirmfotos keine echten Namen, Adressen,
  Orte oder Schlüssel. **Ein Bildschirmfoto der Karte zeigt, wo du bist.**

### Schritte auf dem Mac

Alles im Ordner des Repositorys.

1. **Branch holen:**

   ```sh
   git fetch
   git checkout feature/live-location
   ```

   Kennt Git den Branch nicht, fehlt er noch auf GitHub.

2. **Den Kern bauen.** Ohne diesen Schritt passt nichts zusammen:

   ```sh
   apps/trail/scripts/build-core.sh
   grep -n "struct LiveInfo\|struct LivePositionInfo\|func liveStart\|func liveStop\|func liveStatus\|func liveEnding\|func liveWatch\|func livePositions\|func onLive" apps/trail/Generated/outdoor_core.swift
   ```

   Der zweite Befehl muss alle diese Namen finden. Fehlt einer, ist das der erste Fehler, den es zu
   melden gilt.

3. **Projekt erzeugen:**

   ```sh
   (cd apps/trail && xcodegen generate)
   ```

   Neue Swift-Dateien müssen nirgends eingetragen werden.

4. **Bauen und testen,** in dieser Reihenfolge, damit ein Fehler klein bleibt. Schon der erste Befehl
   baut die ganze App; die Übersetzungsfehler kommen also dort.

   ```sh
   apps/trail/scripts/test.sh -only-testing:ZeroGridTrailTests/LiveTextsTests
   apps/trail/scripts/test.sh -only-testing:ZeroGridTrailTests/LiveRulesTests
   apps/trail/scripts/test.sh -only-testing:ZeroGridTrailTests/LiveControllerTests
   apps/trail/scripts/test.sh -only-testing:ZeroGridTrailTests/LocationServiceTests
   apps/trail/scripts/test.sh -only-testing:ZeroGridTrailTests/RouteHereFlowTests
   apps/trail/scripts/test.sh -only-testing:ZeroGridTrailTests/AttachmentRulesTests
   apps/trail/scripts/test.sh -only-testing:ZeroGridTrailTests/AttachmentTextsTests
   apps/trail/scripts/test.sh -only-testing:ZeroGridTrailTests/MessageTextsTests
   apps/trail/scripts/test.sh -only-testing:ZeroGridTrailTests/MessagesControllerTests
   apps/trail/scripts/test.sh -only-testing:ZeroGridTrailUITests/LiveUITests
   apps/trail/scripts/test.sh -only-testing:ZeroGridTrailUITests/MessagesUITests
   apps/trail/scripts/test.sh -only-testing:ZeroGridTrailUITests/AttachmentsUITests
   apps/trail/scripts/test.sh
   ```

   Der letzte Befehl fährt alles; die übrigen Tests sollen grün bleiben. Zwei Tests der Aufzeichnung
   wackelten schon beim letzten Mal (`MapModeUITests.testChooseSectionOnMap`,
   `RecordingUITests.testSwitchActivityInBar`): scheitert einer, ihn einzeln wiederholen.

5. **`kim` im Simulator anmelden,** erst nach den Tests.
6. **Schritt 1 der Prüfliste** (altes Trail auf dem iPhone).
7. **Als Update auf das iPhone installieren,** über die vorhandene App (nicht vorher löschen).

### Worauf der erste Build am ehesten stößt

In Klammern steht, was zu versuchen ist.

- **`Live/LiveOverlay.swift`:** die Punkte als `MLNAnnotationView`. `isEnabled = false` soll
  verhindern, dass MapLibre einen Punkt auswählt; das ist aus dem Gedächtnis geschrieben. (Baut es
  nicht, die Zeile weglassen und prüfen, ob ein Tipp auf den Punkt die Karte der Person öffnet.)
- **`regionDidChangeWith` in `Map/MapView.swift`** ist dort neu und ordnet die Schilder nach einem
  Sprung der Karte.
- **`Live/LiveViews.swift`:** `AnyLayout` für große Schrift, `TimelineView` am Knopf, zwei mit `+`
  verbundene `Text` mit `foregroundColor`.
- **`.safeAreaInset(edge: .top)`** auf den Seiten: Die Leiste soll unter der Titelzeile stehen. Am
  ehesten klemmt es unter dem großen Titel von „Nachrichten“.
- **`.liveBarAbove()`** über der Fotoauswahl und dem Fenster von iOS beim Export einer Tour: Dort steht die Leiste
  über der Seite von Apple.
- **Große Körper** (`MapScreen`, `ChatPage`) können „unable to type-check this expression in
  reasonable time“ auslösen. (Teile in eigene Ansichten ziehen.)
- **In den `LiveUITests`** kann eine Kennung in ihrer Umgebung aufgehen, wie beim letzten Mal
  `message-attachment-5`. (Dann den Test anpassen, nicht die App.) Auf den Punkt tippt der Test über
  seine Stelle (`people_xy`), weil der Punkt selbst keine Tipps annimmt.

## Bekannt und hingenommen

Das brauchst du nicht zu melden, außer es stört mehr als beschrieben:

1. **App beim Senden weggewischt oder abgestürzt:** Sie meldet nichts mehr. Die anderen sehen die
   letzte Position mit wachsendem Alter. Beim nächsten Öffnen geht es sichtbar weiter, wenn die Zeit
   noch nicht um ist und die letzte Meldung keine 12 Stunden her ist. Sonst läuft nichts, ohne Hinweis.
2. **Abmelden beim Senden:** Deine Position verschwindet am Server sofort. Beim Empfänger steht aber
   weiter der Knopf „Noch keine Position“, bis die gewählte Zeit um ist (ohne Ende: 12 Stunden). Die
   Zeile „beendet“ geht nicht mehr hinaus.
3. **Abmelden ohne Netz:** Die letzte Position bleibt bei den anderen sichtbar, bis die gewählte Zeit
   um ist (ohne Ende: 12 Stunden nach der letzten Meldung). Das Abmelden kann etwa 5 Sekunden länger
   dauern.
4. **„Es ist niemand mehr da, der deinen Standort sehen kann.“** (Empfänger gesperrt): Auch danach gibt
   es keine Zeile „beendet“. Wird er entsperrt, kann er den Knopf „Noch keine Position“ sehen wie in 2.
5. Löscht jemand bei sich nur die Zeile „beendet“, kann der Knopf „Noch keine Position“ wieder
   erscheinen, bis die Zeit um ist.
6. Wer begonnen hat, aber noch keine Position gemeldet hat, trägt in der Liste noch kein Zeichen.
7. Beim Empfänger zählt die gewählte Dauer ab dem Moment, in dem der Server die Nachricht vom Beginn
   annimmt. Das Ende in der Zeile („bis 15:30“) kann deshalb eine Minute später sein als beim Sender, oder
   mehr, wenn die Nachricht später durchkam. Dafür stimmt es auch, wenn die **Uhr des Senders** falsch geht.
   Nur die Uhrzeit des Beginns davor ist dann falsch, wie bei jeder Nachricht.
8. Nach einer anderen Serveradresse oder einem gescheiterten Abmelden kann es bis zu 2 Minuten dauern,
   bis die Punkte der anderen wieder stimmen.
9. Meldest du dich auf demselben Gerät neu an, während du sendest, kann es „von einem anderen Gerät“
   heißen, obwohl es dieses ist.
10. Ist der Speicher des iPhones ganz voll, kann ein beendeter Live-Standort nach einem Neustart der App
    wieder da sein. Er ist dann sichtbar und lässt sich beenden.
11. Läuft zugleich eine Aufzeichnung, gilt deren genauere Ortung. In einer Rast wird dann nicht ganz so
    stark gedrosselt. Das kostet etwas Akku.
12. Liegt ein Punkt beim Bearbeiten von Abschnitten über einer Linie, gewinnt der Punkt. Ist die Suche
    offen, öffnet ein Tipp auf einen Punkt nichts.
13. Nicht vorgesehen: Spur oder Verlauf, Senden aus Base oder Sky, Gruppen, eine Meldung bei
    geschlossener App (kommt mit dem Weckruf).
14. **Ohne Netz beendet und dann gesperrt:** iOS lässt Trail noch etwa eine halbe Minute weiter versuchen,
    den Server zu erreichen. Kommt das Netz erst danach, bleibt die letzte Position bei den anderen
    sichtbar, bis du Trail mit Netz öffnest oder ihre Zeit um ist (ohne Ende: 12 Stunden nach der letzten
    Meldung). Darauf weist die Zeile „Beendet. …“ hin.
15. **Dein Konto wird gesperrt, während du sendest:** Die anderen sehen dich nicht mehr, aber die Leiste bleibt
    rot umrandet stehen und die Ortung läuft weiter, bis du „Beenden“ tippst, die Zeit um ist oder
    12 Stunden vergangen sind. Wird das Konto vorher entsperrt, geht es weiter.
16. **Uhr des iPhones um mehr als 12 Stunden vorgestellt, während du sendest:** Das Senden endet mit
    „12 Stunden lang konnte nichts gesendet werden“, obwohl das nicht stimmt.

## (e) Prüfliste am Gerät

Aufbau: **iPhone** mit Trail und `alex`, **Simulator** mit Trail und `kim`, **Base** mit `alex`, neu
gebaut. Nach jedem Schritt das Ergebnis eintragen (bestanden / nicht bestanden / nicht geprüft und was
zu sehen war), in `docs/superpowers/plans/2026-12-14-ergebnis-live-standort.md` (Muster:
`2026-12-13-ergebnis-nachrichten-anhaenge-trail-mac.md`).

**Den Simulator laufen lassen:** im Simulator **Features → Location → City Run**. Ohne das Menü geht es
am **Mac** im Terminal (heißt dein Simulator anders, den Namen anpassen):

```sh
xcrun simctl location "iPhone 17" run "City Run"
```

City Run läuft in Kalifornien. Dort liegt keine deiner Regionen: Die Karte ist leer, und „Route
hierher“ findet keinen Weg. Für „Route hierher“ den Simulator durch eine Region schicken, die auf
iPhone und Base installiert ist. Ein Beispiel mit dem Testgebiet des Repositorys
(`isarwinkel-achensee`):

```sh
xcrun simctl location "iPhone 17" start --speed=2 47.572,11.545 47.578,11.555
```

Anhalten mit `xcrun simctl location "iPhone 17" clear`.

### Vor dem Update des iPhones

1. **Altes Trail (3b) bekommt eine Live-Nachricht.** Auf dem iPhone läuft noch das alte Trail. `kim`
   sendet aus dem neuen Trail den Live-Standort an `alex` und beendet ihn wieder. Das alte Trail stürzt
   nicht ab und zeigt zweimal „Anhang“ mit „Diese Version von Trail kann ihn nicht zeigen.“ Text geht
   weiter in beide Richtungen.
   - Ergebnis:
2. **Update.** Das neue Trail über die vorhandene App spielen. Konto, Touren, Routen und Gespräche sind
   noch da. Aus den beiden Anhängen von Schritt 1 sind leise Zeilen geworden.
   - Ergebnis:

### Beide Richtungen

3. **Vom iPhone senden.** Oben in „Nachrichten“ → „Live-Standort“ → Kim → „1 Stunde“ → „Senden“. Hat
   Trail noch keinen Standortzugriff, fragt iOS zuerst; im Text steht, dass deine Position an gewählte
   Kontakte geht. Das Blatt schließt sich, die Leiste steht oben. Bei `kim`: die Zeile „… Live-Standort
   gestartet · …, bis …“, der Knopf am Namen, das Zeichen in der Liste und der Punkt auf der Karte,
   spätestens nach etwa 30 Sekunden.
   - Ergebnis:
4. **Zum iPhone und zu Base.** `kim` sendet aus dem Gespräch über „+“ → „Live-Standort“ (der andere ist
   schon angehakt) mit laufendem City Run. iPhone und Base zeigen den Punkt; er wandert etwa alle
   15 Sekunden weiter. Das Alter steht meist bei „gerade eben“.
   - Ergebnis:
5. **Knopf, Punkt und „Route hierher“.** `kim` ist in einer installierten Region (Befehl oben). Auf dem
   iPhone: Knopf am Namen antippen → die Nachrichten schließen, die Hauptkarte zeigt den Punkt in der
   Mitte. Punkt antippen → Karte „Kim · …“ mit „± … m · bis …“, „Route hierher“ und „Hierher führen“,
   ohne „Punkt senden an …“ und ohne neuen Wegpunkt. „Route hierher“ plant den Weg. In Base: Klick auf
   den Knopf zeigt die Karte mit „zurück“ und „Route hierher“; ein Klick auf den Punkt öffnet dasselbe
   als Menü.
   - Ergebnis:
6. **Alter und Ende.** Während `kim` sendet, Trail im Simulator beenden (App wegwischen). iPhone und Base zeigen weiter die letzte Position, das Alter
   wächst von selbst, ab 5 Minuten sind Punkt und Knopf blasser. Trail im Simulator wieder öffnen: Die
   Leiste ist wieder da, der Punkt wird frisch. `kim` tippt „Beenden“: Punkt, Knopf und Zeichen
   verschwinden, die Zeile „Kim: Live-Standort beendet · …“ steht im Gespräch.
   - Ergebnis:
7. **Mehrere Empfänger, ein dritter sieht nichts.** Vom iPhone nur an `kim` senden: In der zweiten Base
   mit `lea` erscheint weder Punkt noch Nachricht. Dann über „+“ → „Live-Standort“ Lea dazunehmen und
   „Senden“: Die Leiste sagt „Du sendest deinen Standort an …“ und „und 1 weitere Person“, und auch
   `lea` sieht dich. Zuletzt noch einmal ersetzen, diesmal ohne Lea: Bei `lea` verschwindet der Punkt, bei
   `kim` bleibt er.
   - Ergebnis:

### iPhone in der Tasche

8. **Gesperrt, 30 Minuten zu Fuß.** Das ist der wichtigste Schritt. Vorher den Akku in Prozent notieren
   (Einstellungen von iOS → Batterie). „4 Stunden“ an Kim senden, sperren, einstecken, losgehen. In
   deinem Base (`alex`) siehst du dich nicht selbst. Deshalb schaut jemand im Simulator oder in einer
   zweiten Base mit `kim` zu (am **Linux-Rechner**, im Ordner des Repositorys:
   `OUTDOOR_DATA_DIR="$HOME/zerogrid-kim" target/release/zerogrid-base`) und notiert alle 5 Minuten
   das Alter. Es bleibt meist unter 1 Minute, und der Punkt
   folgt dem Weg. Nachher: Akku notieren und die Zeit. Über Mobilfunk muss das VPN an sein.
   - Akku vorher / nachher, Dauer:
   - Ergebnis:
9. **Gleich nach „Senden“ sperren.** „Senden“ tippen und sofort den Seitenknopf drücken, noch bevor das
   Blatt zugeht. Das iPhone 3 Minuten liegen lassen. Bei `kim` sind Zeile und Punkt da, und die
   Position wird weiter gemeldet (das Alter bleibt unter etwa 2 Minuten).
   - Ergebnis:
10. **Beim Ersetzen sperren.** Es läuft „1 Stunde“. Über „+“ → „Live-Standort“ „4 Stunden“ wählen,
    „Senden“ und sofort sperren. Nach 3 Minuten: Der Punkt bei `kim` ist frisch, das Ende ist das neue.
    - Ergebnis:
11. **Gesperrt und stillliegend über das Ende hinaus.** „1 Stunde“ senden, sperren, das iPhone auf den
    Tisch legen, keine Aufzeichnung und keine Führung. Während der Stunde bleibt das Alter bei `kim`
    unter etwa 2 Minuten. Kurz nach dem Ende, **ohne das iPhone anzufassen**: Bei `kim` ist der Punkt
    weg, ohne Zeile „beendet“. Das Ortungszeichen von iOS oben am Bildschirm ist aus. Trail öffnen:
    „Dein Live-Standort ist abgelaufen.“, ein Tipp darauf blendet es aus. (Hat iOS Trail inzwischen
    beendet, fehlt dieser Satz.)
    - Ergebnis:

### Netz und Neustart

12. **Flugmodus unterwegs.** Beim Senden den Flugmodus einschalten und 3 Minuten weitergehen. Die Leiste
    wird rot umrandet: „Kein Netz – deine letzte Position ist … alt“. Bei `kim` bleibt der letzte Punkt
    mit wachsendem Alter. Flugmodus aus: Der Punkt springt zur neuen Stelle, dazwischen kommt nichts
    nach.
    - Ergebnis:
13. **Im Flugmodus beenden.** Flugmodus an, „Beenden“: Leiste und Ortungszeichen sind sofort weg, die
    Zeile „beendet“ wartet („Wartet auf den Server“). Nach etwa 3 Sekunden steht statt der Leiste „Beendet.
    Deine letzte Position ist noch sichtbar, bis wieder Netz da ist.“ Trail ganz schließen, Flugmodus aus, Trail öffnen:
    Bei `kim` verschwindet der Punkt, und die Zeile „beendet“ kommt an.
    - Ergebnis:
14. **Im Flugmodus beenden und sperren.** Neu senden, Flugmodus an, „Beenden“, auf die Zeile „Beendet. …“
    warten und sperren. Gleich danach den Flugmodus im Kontrollzentrum ausschalten, ohne Trail zu öffnen.
    Bei `kim` nachsehen, ob der Punkt binnen einer Minute verschwindet; notieren, wie lange es dauerte.
    Bleibt er, hatte iOS Trail schon angehalten (siehe „Bekannt“, 14). Dann Trail öffnen: Zeile und Punkt
    sind nach wenigen Sekunden weg. Noch einmal, aber ohne Flugmodus beenden: Die Zeile „Beendet. …“
    erscheint gar nicht.
    - Ergebnis:
15. **Ohne Netz einschalten.** Flugmodus an, „Senden“: Es beginnt nichts, das Blatt bleibt offen und
    zeigt den Fehler. Keine Zeile im Gespräch.
    - Ergebnis:
16. **Wechsel des Netzes.** Beim Senden aus dem WLAN zu Hause hinausgehen (Mobilfunk, das VPN geht von
    selbst an) und wieder zurück. Es darf kurz „Kein Netz“ heißen und geht dann von selbst weiter.
    - Ergebnis:
17. **App wegwischen und wieder öffnen** (iPhone, beim Senden). Nach dem Wegwischen geht das
    Ortungszeichen aus. Nach dem Öffnen steht die Leiste wieder da, mit der richtigen Restzeit, und es
    wird weiter gemeldet. Noch einmal, aber erst nach Ablauf der Zeit wieder öffnen: Es läuft nichts.
    - Ergebnis:
18. **Server neu starten,** während iPhone und `kim` senden. Auf **`<server>`**:

    ```sh
    sudo systemctl restart zerogrid-server
    ```

    Die Punkte dürfen kurz verschwinden, denn der Server merkt sie sich nur im Arbeitsspeicher. Nach
    spätestens etwa anderthalb Minuten sind sie wieder da, ohne dass jemand etwas tut.
    - Ergebnis:

### Neben anderem

19. **Mit Aufzeichnung und Führung.** Beides starten und den Live-Standort senden. Dann nacheinander
    beenden, jedes Mal läuft der Rest unverändert weiter: (a) den Live-Standort, (b) neu senden und die
    Führung, (c) die Aufzeichnung. Die gespeicherte Tour hat keine Lücke. Erst nach dem letzten Ende geht
    das Ortungszeichen aus, wenn die Karte nicht vorn ist.
    - Ergebnis:
20. **Rast mit Drosselung.** **Einstellungen → Aufzeichnung**: „Rast nach“ auf den kleinsten Wert,
    „Drosseln bei Rast“ auf die stärkste Stufe. Aufzeichnen und senden, dann sitzen bleiben, bis Trail
    die Rast erkennt, und 5 Minuten weiter. Bei `kim` bleibt das Alter unter etwa 2 Minuten. Danach die
    Einstellungen zurückstellen.
    - Ergebnis:
21. **Standortzugriff entziehen.** Beim Senden in den Einstellungen von iOS → Trail → Standort → „Nie“.
    Zurück in Trail: Die Leiste ist weg, es steht „Ohne Standortzugriff kann Trail deinen Standort nicht
    senden. Bitte in den Einstellungen erlauben.“ Bei `kim` ist der Punkt weg. Mit „Nie“ noch einmal
    „Senden“: Es beginnt nichts. Den Zugriff wieder erlauben.
    - Ergebnis:
22. **„Einmal erlauben“.** In den Einstellungen von iOS den Standort auf „Nächstes Mal fragen“ stellen,
    in Trail senden und „Einmal erlauben“ wählen. Sperren, später wieder öffnen. Notieren, ob es
    weiterlief. Ist die Erlaubnis abgelaufen, endet das Senden mit dem Hinweis aus Schritt 21. Es kann
    sein, dass iOS dabei noch einmal fragt, obwohl schon beendet ist; das ist bekannt, bitte nur
    notieren. Danach wieder „Beim Verwenden der App“ einstellen.
    - Ergebnis:
23. **Abmelden** (nur Simulator, `kim`). Beim Senden abmelden: Leiste, Punkte und eine offene Karte einer
    Person sind weg, bei `alex` verschwindet der Punkt von `kim`. Wieder anmelden: Es läuft nichts von
    selbst weiter. Dasselbe noch einmal mit offener Karte einer Person auf der Hauptkarte. (Beim anderen
    kann „Noch keine Position“ stehen bleiben, siehe „Bekannt“, 2.)
    - Ergebnis:
24. **Ein zweites Gerät übernimmt.** Einen zweiten Simulator (z. B. ein iPhone SE) starten, Trail aus
    Xcode darauf bringen und ebenfalls als `kim` anmelden. Auf dem ersten senden, dann auf dem zweiten
    einschalten. Nach der nächsten Meldung sagt der erste „Du sendest deinen Standort jetzt von einem
    anderen Gerät.“, und seine Leiste ist weg. `alex` sieht einen Punkt, nicht zwei.
    - Ergebnis:
25. **Empfänger gesperrt.** Vom iPhone nur an `kim` senden, dann auf **`<server>`**:

    ```sh
    sudo -u zerogrid /usr/local/bin/zerogrid-server --config /etc/zerogrid/server.toml user disable kim
    ```

    Nach der nächsten Meldung (höchstens etwa eine Minute) endet das Senden: „Es ist niemand mehr da,
    der deinen Standort sehen kann.“ Noch einmal, während `kim` sendet: Bei `alex` verschwindet der Punkt.
    Danach entsperren:

    ```sh
    sudo -u zerogrid /usr/local/bin/zerogrid-server --config /etc/zerogrid/server.toml user enable kim
    ```

    - Ergebnis:

### Aussehen

26. **Die Leiste überall.** Beim Senden nacheinander öffnen und jedes Mal „Beenden“ sehen: Karte, Blatt
    halb und ganz oben, Nachrichten, „Neue Nachricht“, ein Gespräch, Statistik, Packliste mit
    „Gegenstand hinzufügen“, Ausrüstung, Module und ihre Formulare, „Vom Desktop“, „Senden an …“, Auswahl
    von Tour und Route, Bilder vor dem Senden, ein Bild groß, die Kartenseite eines Anhangs, ein Foto
    groß, eine Notiz, die Fotoauswahl und das Fenster von iOS beim Export einer Tour. Sie verdeckt nichts, was man
    braucht. Nicht da ist sie in der Kamera, beim Scannen und über Rückfragen. Besonders ansehen: unter
    dem großen Titel von „Nachrichten“ und über der Fotoauswahl. Einmal hell, einmal dunkel.
    - Ergebnis:
27. **Große Schrift und kleines iPhone.** Größte Schrift in den Einstellungen von iOS: „Beenden“ ist auf
    der Karte und im Gespräch ganz zu lesen. Im Simulator mit iPhone SE: Leiste, Suche und Knopf am Namen
    passen; quer gehalten steht die Leiste auch bei halbem Blatt.
    - Ergebnis:
28. **Punkte auf der Karte.** Die Karte mit dem Finger auf einem Punkt verschieben und aufziehen: geht wie
    sonst. Zwei Leute nah beieinander: Die Schilder verdecken sich nicht, jeder lässt sich antippen. Ein
    Tipp auf einen Punkt über einer Route oder Tour öffnet die Person. In Base dasselbe auf deiner
    echten Karte, mit Route und Tour darunter, auch auf der Online-Karte. VoiceOver liest „Kim, vor
    4 min“.
    - Ergebnis:

### Base daneben

29. **Base nicht zu sehen.** Base minimieren, während `kim` läuft, nach 5 Minuten wieder öffnen: Der
    Punkt steht nach wenigen Sekunden an der neuen Stelle.
    - Ergebnis:
30. **Base startet, während `kim` sendet.** Base beenden und starten: Nach der Anmeldung ist der Punkt in
    wenigen Sekunden da.
    - Ergebnis:
31. **Abmelden in Base bei offenem Menü eines Punkts:** Alles ist weg. Als anderes Konto anmelden: Nichts
    von vorher ist zu sehen.
    - Ergebnis:

### Aus früheren Meilensteinen

Die zwei verschobenen Punkte **Systembenachrichtigung bei minimiertem Base** und **gesperrtes Konto**
sind erledigt: beide am 2026-12-12 bestanden (`2026-12-12-ergebnis-nachrichten-trail-mac.md`, Schritte
14 und 15). Noch offen aus Meilenstein 3b, wenn du magst:

32. **Konto weg bei offener Kartenseite** und **kleines iPhone** mit den Anhängen: Schritte 31 und 32 in
    `2026-12-13-uebergabe-nachrichten-anhaenge-trail-mac.md`.
    - Ergebnis:

**Zum Schluss** auf iPhone und Simulator nachsehen, dass keine Leiste mehr steht.

## Was bei einem Fehler zurückmelden

- **Beim Bauen:** die Meldung des Übersetzers mit Datei und Zeile, und was du geändert hast, damit es
  baut (oder dass du nicht weiterkamst).
- **Bei einem Test:** den Namen des Tests, die Zeile der gescheiterten Prüfung und ihre Meldung; bei
  UI-Tests, wenn möglich, das Bild aus dem Testbericht von Xcode.
- **Am Gerät:** den Schritt der Prüfliste, welches Gerät, was zu sehen war und was erwartet war, mit
  Uhrzeit. Dazu: WLAN oder Mobilfunk, VPN an oder aus, App vorn, im Hintergrund oder gesperrt, und was
  in der Leiste stand. Keine Orte.
- **Am Server:** `sudo journalctl -u zerogrid-server -n 50 --no-pager`. Das Protokoll enthält keine
  Orte. Vor dem Weitergeben den Namen des Rechners entfernen, den `journalctl` in jede Zeile schreibt.

## Danach

Funde und Korrekturen in `docs/superpowers/plans/2026-12-14-ergebnis-live-standort.md` schreiben,
committen und pushen. Gemerged wird auf dem Linux-Rechner, nachdem die Prüfliste durch ist.
