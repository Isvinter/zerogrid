# Übergabe Flüge aus Sky an Base an den Mac (Task 9)

Stand: 2026-12-02 · Branch `feature/sky-send` (von `main`) · Plan
`docs/superpowers/plans/2026-12-02-fluege-sky-senden.md` · Entwurf
`docs/superpowers/specs/2026-12-01-fluege-sky-nach-base-design.md`

Das Vorhaben ist erst fertig, wenn der Test vom echten iPhone zur echten Base gelaufen ist.

## Erledigt (Linux)

- Tasks 1 bis 8: Crate `core-transfer`, Empfang von Flügen in Base, Kopplung, Sendeablauf und Status
  in Sky (`apps/sky/src-tauri/src/send.rs`), Plugin-Seite in Rust, Flugseite in Sky, Testprogramm
  `tour-send --sky`, Doku (siehe `git log main..feature/sky-send`).
- Task 9 (dieser Commit): die Swift-Seite von zwei neuen Plugin-Befehlen und diese Übergabe.
  **Swift ließ sich auf Linux nicht bauen. Der erste Schritt unten ist der Build.**
- Die Schlussprüfung des ganzen Branchs auf Linux läuft **nach** diesem Task. Auf dem Mac also erst
  starten, wenn sie durch ist, damit die Arbeit vom geprüften Stand ausgeht (`git log -1` im Branch).

## Was neu in Swift ist

Alles in `apps/sky/plugins/vario-sensors/ios/Sources/VarioSensorsPlugin.swift`:

- `deviceName`: antwortet mit dem Objekt `{ "name": UIDevice.current.name }` (kein bloßer String).
  Sky meldet sich in Base als „<Name> (Sky)“.
- `excludeFromBackup`: nimmt `{ "path": "<absoluter Ordner>" }` und setzt
  `URLResourceValues.isExcludedFromBackup = true` für den Pfad. Sky legt `transfer`
  (Library/Application Support, nicht Dokumente) bei jedem Start an und ruft es dafür auf (abseits des
  Hauptthreads), außerdem vor und nach dem Koppeln. Fehlt der Pfad oder scheitert
  das Setzen, lehnt der Befehl mit einem Text ab.
- **Der QR-Scanner (`scanQr`) lässt jetzt auch Kopplungscodes durch**, `zerogrid://pair?…` (Schema
  `zerogrid`, Host `pair`), zusätzlich zu `http(s)://`. Vorher kamen nur Adressen der Freigabe durch.
  Welche Art wo gilt, entscheidet Rust: `scan_map_source` weist Kopplungscodes ab, `scan_pair_code`
  nimmt nur sie an. Der Hinweistext bei fremden Codes nennt jetzt beide Orte in Base.

## Schritte auf dem Mac

1. **Branch holen und bauen.** `git fetch`, `git checkout feature/sky-send`. Dann wie in
   `docs/sky/ios-test.md` den iOS-Build von Sky (und `cargo test -p vario-app` zur Sicherheit). Swift-Fehler in
   `VarioSensorsPlugin.swift` beheben, vor allem in `deviceName`, `excludeFromBackup` (Aufruf
   `invoke.parseArgs`) und `shareAddress`. Die Namen der Tauri-Swift-API gegen die Version prüfen, die
   das Projekt einbindet. Jede Korrektur im Commit nennen.
2. **Koppeln.** Base auf Linux als Build dieses Branchs starten (Schema und Protokoll unverändert,
   `VERSION = 1`). **Vor dem ersten Start eines neuen Base-Builds den ganzen Datenordner sichern**
   (README, „Backup“). In Base „Gerät koppeln“, in Sky „Mit Base koppeln“ und den QR-Code scannen. Die
   Geräteliste von Base zeigt „<iPhone> (Sky)“. Die Kopplung muss einen Neustart von Sky überstehen.
3. **Den Flug vom 29.11. einzeln senden.** Ist er in Base noch nicht, meldet Base ihn. Ist er dort schon
   importiert (Datei-Import), meldet der Abgleich ihn als vorhanden: Es wird nichts hochgeladen,
   **kein zweiter Flug** entsteht, Base zeigt keine Meldung, und Sky zeigt „gesendet“.
4. **Sammeln und Unterbrechen.** „Neue an Base senden“; Abbrechen mitten im Senden; „Start“ während des
   Sendens (das Senden muss sofort anhalten, Vario und Aufzeichnung unberührt); App in den Hintergrund und
   wieder zurück. Das nächste Senden macht dort weiter, ohne etwas doppelt anzulegen.
5. **Gelöschter Flug.** Einen in Base gelöschten Flug einzeln senden. Sky zeigt „In Base bestätigen“.
   Nach „Neu anlegen“ in Base steht in Sky „gesendet“.
6. **Ordner `transfer` prüfen.** Er darf in der Dateien-App nicht erscheinen (liegt nicht in Dokumente) und
   muss vom Backup ausgenommen sein (zum Beispiel über ein Backup auf den Mac und einen Blick in das
   Abbild, oder mit einer kleinen Debug-Ausgabe von `URLResourceValues.isExcludedFromBackup`).
7. **Gegenprobe mit Trail.** Eine Tour aus Trail an Base senden: einmal mit der **installierten** App (altes
   Protokollverhalten muss gehen), einmal mit einem **neuen** Build.
8. **Fehler als Liste zurück nach Linux.** Jeden Fund mit Schritt, erwartetem und tatsächlichem
   Verhalten.

## Offene Punkte, die nur das Gerät beantwortet

- **Kamera und Kopplungscode:** Erkennt der Scanner den Code aus „Gerät koppeln“ zuverlässig (Größe,
  Helligkeit, Entfernung)? Der Code enthält mehr Text als der der Freigabe und ist damit dichter.
  Hilft Abbrechen und erneut Scannen, wenn er nicht gleich erkannt wird? Geht die Eingabe von Hand?
- **Berechtigung für das lokale Netz:** Der Text in `apps/sky/src-tauri/Info.ios.plist`
  (`NSLocalNetworkUsageDescription`) nennt jetzt das Laden von Karten und das Senden von Flügen. Prüfen,
  ob der Dialog beim ersten Senden erscheint, der Text stimmt und ein „Nicht erlauben“ zu einer
  verständlichen Meldung führt (Trail zeigte dort Verhalten, das man nachprüfen sollte).
  Der Dialog kommt nur einmal je Installation: zum Wiederholen Sky löschen und neu installieren.
- **Hintergrund:** Das Anhalten beim Verlassen der App hängt am Tauri-Ereignis
  `WindowEvent::Focused(false)` des Hauptfensters. Ob iOS es beim Wechsel in den Hintergrund und beim
  Sperren zuverlässig sendet, ist ungeprüft (Schritt 4 beantwortet es). Kommt es nicht, bräuchte es einen
  Swift-Hook auf `UIApplication.willResignActiveNotification`, der dasselbe auslöst.
- **Fokusverlust beim ersten Koppeln oder Senden:** Erscheint der Dialog „lokales Netzwerk“, verliert
  das Fenster vielleicht den Fokus (`Focused(false)`), und Sky hält das Koppeln oder Senden an; Sky zeigt
  dann „Unterbrochen. Bitte noch einmal versuchen.“ bzw. „Unterbrochen; das nächste Senden macht dort
  weiter.“ Auf dem Gerät prüfen. Bestätigt es sich, nur bei einem echten Wechsel in den Hintergrund
  anhalten (etwa über `UIApplication.didEnterBackgroundNotification` statt `Focused(false)`).
- **Folgen von `UIDevice.current.name`:** Ab iOS 16 liefert das ohne Berechtigung oft nur „iPhone“. Dann
  heißt das Gerät in Base „iPhone (Sky)“. Das ist hinnehmbar, falls es so kommt; bitte notieren.

## Hilfen

- Ohne iPhone senden `tour-send --sky` (README, „Flüge von Sky“) und der Desktop-Selbsttest von Sky mit
  `VARIO_SMOKE_PAIR` (`apps/sky/CLAUDE.md`) wie Sky. Beides läuft auch auf dem Mac, etwa um Base von dort
  zu prüfen. Beim Selbsttest das Fenster nicht anklicken, weil schon Fokusverlust das Senden anhält.
- Testflüge sind erfunden. Echte Flüge des Nutzers kommen nicht ins Repository.
