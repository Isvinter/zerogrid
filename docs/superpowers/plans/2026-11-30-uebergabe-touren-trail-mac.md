# Übergabe Touren von Trail nach Base an den Mac (Task 8)

Stand: 2026-11-30, Abnahme auf dem Mac 2026-12-01 · Branch `feature/tour-transfer` (von `main`, 0cfdb6e) · Plan
`docs/superpowers/plans/2026-11-30-touren-trail-nach-base.md` · Entwurf
`docs/superpowers/specs/2026-11-30-touren-trail-nach-base-design.md`

## Erledigt (Linux, Meilenstein 1)

- Entwurf und Plan: 4dea1e7, eaf167d.
- Task 1 (Speicher und Merkmale einer Tour): 05d5817 `Add storage and marks for sending tours`,
  fc51181 `Create the transfer tables strictly`.
- Task 2 (Protokoll, Kopplung, Sitzungen): e2a0606 `Add pairing and signed sessions for tour transfer`.
- Task 3 (Uploads annehmen, über HTTP): fadc911 `Receive tour uploads in the home network share`.
- Task 4 (Import, Rückfragen, Neustart): 860fdad `Import received tours and keep questions for Base`,
  6c799db `Store imported tours in one transaction`.
- Task 5 (Sendeseite im Kern, Testprogramm): a00194b `Send tours from the core and add a test sender`,
  8161156 `Prove Base again before resending and keep waiting tours`,
  982248b `Retry refused sessions and leave deleted tours alone in a batch`.
- Task 6 (Base: Kopplung, Geräte, Start mit Base): 32d45ff `Let Base pair devices and start sharing on
  launch`, 36fcd0e `Close old pairing codes on reload and copy them reliably`.
- Task 7 (Base: Empfang und Rückfragen): e9ec810 `Show received tours and their questions in Base`,
  bb9efcb `Keep newer tour names, lists and details while tours arrive`,
  404651e `Read the tour list one at a time and track typed names`,
  3cae9b5 `Open no tour over a name typed while waiting`.
- Task 8 (FFI, Doku, Übergabe) besteht aus mehreren Commits: 7fb493a `Expose tour transfer to Trail and
  document it` (`crates/core-ffi/src/transfer.rs`, Tests `crates/core-ffi/tests/transfer.rs`, README: Base
  empfängt, Testprogramme, fehlende Verschlüsselung; Trail nur als „kommt mit Meilenstein 2“), e0d0ec8
  `Correct the transfer examples, codes and waiting rules` und die Commits der Schlussrunde
  (`Reject empty data folders and tighten the transfer edges`, `Make the transfer examples safe to paste
  and correct the handover`, `Handle quota errors and listener panics in the receiver`, `Resume when Base is
  missing the end of an upload`, `Make the pairing example visible and correct the codes in the handover`), danach nur noch Doku.
- `cargo test --workspace`: 1358 Tests grün, 4 ignoriert; Clippy, `cargo fmt --all --check` und `pnpm build` in
  `apps/base/ui` sauber. Die Zahl gehört zum Stand nach dem Commit (`Make the pairing
  example visible and correct the codes in the handover`; der Code ist seit `Resume when Base is missing the
  end of an upload` unverändert); davor, nach 7fb493a und e0d0ec8, waren es 1350 Tests und 4 ignorierte.

## Erledigt (Mac, Meilenstein 2)

Die ersten Schritte auf dem Mac sind erledigt: Branch geholt, Kern gebaut und getestet,
`build-core.sh` und `xcodegen generate` gelaufen, `test.sh` vor Task 9 grün.

- Kern auf macOS: `cargo test --workspace --exclude zerogrid-base --exclude region-builder` war der
  erste Lauf von `core-share` mit `rustix` auf macOS. Ein Test scheiterte, weil APFS Groß- und
  Kleinschreibung nicht unterscheidet. Den Test korrigiert e34df63 `Keep the outbox test apart from
  case-insensitive disks`; der Code war richtig. Unter `crates/` kam
  seit b6795cc sonst nur der Test `stopping_ends_the_connection` dazu (siehe „Offen“). An `apps/base`, `Cargo.toml` und `Cargo.lock` hat sich nichts geändert.
- Task 9: 9c9e692 `Pair Trail with Base and run transfers`.
- Task 10: 2ce8ac1 `Send tours to Base from Trail's list and details`, 733b40f `Keep the send views
  readable with large text` (nach der Prüfung von Hell, OLED-Dunkel und großer Schrift).
- `apps/trail/scripts/test.sh` ist grün: Unit-Tests und alle 93 UI-Tests, davon 4 Tests zum Senden gegen
  `share-serve --pair`. Das Skript startet für jeden Test, der einen Code anfordert, einen eigenen
  `share-serve --pair` mit eigenem Ordner, ab Port `SHARE_PORT + 2` (8768), und beendet ihn am Schluss.

## Abnahme mit iPhone und echter Base (Task 11)

Trail lief als Release-Build von 733b40f auf einem iPhone, Base auf Linux auf dem Stand b6795cc mit
einem neuen Testordner. Die Änderungen nach b6795cc betreffen nur Trail und einen Test des Kerns
(siehe oben), Base im Test entsprach also dem Stand dieses Branchs.

- **Bestanden:** koppeln, eine kleine Tour senden und in Base „Anzeigen“, mehrere gesammelt senden.
  Unterbrechungen (WLAN aus, Trail im Hintergrund, Base neu gestartet): Die Tour setzt jedes Mal fort und
  erscheint genau einmal. Rückfragen zu einer geänderten und zu einer in Base gelöschten Tour, mit „Ja“
  und „Nein“. Die Frage bleibt nach einem Neustart von Base. Karten aus Base in Trail und Sky laden, auch
  während des Sendens. Beim Empfang eine Notiz derselben Tour schreiben, beim Senden eine Aufzeichnung laufen
  lassen, das Gerät in Base entfernen, den Zugriff aufs lokale Netz verbieten und wieder erlauben, Export und
  Import als Datei (diese Punkte hat der Nutzer am 2026-12-01 nachträglich bestätigt).
- **Größte Tour etwa 250 MB.** Pakete ab 1 GB sind **nicht getestet**. Plan und Entwurf nennen für die
  Abnahme jetzt 200–300 MB.
- **Unterbrechung melden:** Nach „WLAN aus“ oder Flugmodus dauert es etwa 10–20 s, bis Trail die
  Unterbrechung meldet. Das ist so akzeptiert.
- **Adresswechsel von Base** (anderer Port und andere IP, Karten-Code neu scannen, danach senden): **nicht
  getestet**. Der Nutzer holt das bei Gelegenheit nach und sieht darin keinen Grund gegen den Merge.

## Drei Korrekturen in Trail (erledigt auf dem Mac, 2026-12-01)

Gefunden beim Lesen des Trail-Teils (b6795cc bis 7ad8530) auf Linux; dort lässt sich Trail nicht
ausführen. Jede Korrektur beginnt mit einem Test, der zuerst scheitert. Der Kern ändert sich dafür
nicht. Danach `apps/trail/scripts/test.sh`.

**Erledigt** im Commit `Send only the tours that count and ask to pair again`. Die neuen Tests scheiterten
vorher alle, aus dem erwarteten Grund (der UI-Test zeigte „2 gesendet“ statt „1 gesendet“):
`testBatchSendsOnlyToursInBatch`, `testBatchFailureShowsInList`,
`testPairCodeErrorsWhileSendingAskToPairAgain` (Koppeln, einzeln geworfen, in `stopped`, als Fehler der
Tour, gesammelt in `stopped` und geworfen) und der UI-Test `testBatchSkipsSentTours`. Die drei genannten
Tests haben jetzt Einträge mit `inBatch: true`. Eine Tour ohne Eintrag in `states` zählt beim Sammelsenden
nicht. Scheitert das Sammelsenden als Ganzes, steht derselbe Text in `message` und in `summaryText`.
Danach `apps/trail/scripts/test.sh` grün: 19 Tests in `TransferControllerTests`, 94 UI-Tests.

1. **Sammelsenden zählt übersprungene Touren mit (vor dem Merge).** `TracksList` gibt `sendNew` alle Tracks.
   Mit `batch: true` lässt der Kern die anderen zwar, wie sie sind, nennt sie aber mit ihrem bisherigen Status
   in `SendSummaryInfo.tours` (siehe „In a batch nothing happens without news“ in
   `crates/core-share/tests/send.rs`). Bei 10 schon gesendeten und 3 neuen Touren steht deshalb „13 gesendet“
   statt „3 gesendet“ da, und „Tour i von n“ zählt alle 13.
   - Korrektur: `sendNew` gibt nur Touren mit `states[id]?.inBatch == true` weiter. Gibt es keine, sendet es
     nichts.
   - Tests: ein Unit-Test mit Touren mit und ohne `inBatch`, der die an den Kern übergebenen Touren prüft.
     Dazu ein UI-Test mit einer schon gesendeten und einer neuen Tour: „1 gesendet“.
   - `testSendUsesOffsetAtTourStart` und `testBatchEndsWithSummary` rufen `sendNew` ohne Status auf. Sie
     brauchen dann Einträge mit `inBatch: true`. Auch `testOnlyOneSendAtATime` braucht sie: Es bliebe sonst
     grün, ohne `sendNew` noch zu prüfen.
2. **Scheitert das Sammelsenden als Ganzes, steht in der Liste nichts.** Wirft `sendTours` (z. B.
   `export_no_space` oder `storage`), setzt `run` nur `message`. `SendNewToursButton` zeigt aber nur
   `summaryText`. Der Grund muss auch in der Liste stehen. Test: `sendNew` mit einem Fehler, dessen Text dort
   ankommt.
3. **`transfer_pair_expired` und `transfer_pair_used` beim Senden.** Trail zeigt dort die Texte der
   Kopplung. Beim Senden (auch in `stopped`) soll es wie bei `transfer_not_paired` zum neuen Koppeln raten
   (siehe „Fehlercodes“). Beim Koppeln bleiben die Texte, wie sie sind. Test: beide Codes beim Koppeln, beim
   einzelnen Senden und beim Sammelsenden.

## Für Swift wichtig

### Namen

Aus den Bindings, die `uniffi-bindgen` (uniffi 0.32.2) auf Linux aus der Bibliothek erzeugt hat.
Beim ersten Lauf von `build-core.sh` gegen `apps/trail/Generated/outdoor_core.swift` prüfen.

| Rust | Swift |
|---|---|
| `pair_with_base(code, device_name)` | `pairWithBase(code:deviceName:) throws -> PairedBaseInfo` |
| `paired_base()` | `pairedBase() throws -> PairedBaseInfo?` |
| `unpair_base()` | `unpairBase() throws` |
| `is_pair_code(text)` | `isPairCode(text:) -> Bool` |
| `outbox_dir()` | `outboxDir() -> String` |
| `refresh_waiting()` | `refreshWaiting() throws -> Bool` |
| `tour_transfers()` | `tourTransfers() throws -> [TourTransferInfo]` |
| `send_tours(tours, batch, observer)` | `sendTours(tours:batch:observer:) throws -> SendSummaryInfo` |
| `pause_sending()`, `cancel_sending()` | `pauseSending()`, `cancelSending()` (werfen nicht) |
| `SendObserver` | `protocol SendObserver: AnyObject, Sendable { func onProgress(progress: SendProgressInfo) }` |

Typen (alle `Equatable, Hashable`, IDs als `String`):

- `PairedBaseInfo { baseId, address, pairedAtMs: Int64 }`. Enthält keinen Schlüssel.
- `TourTransferInfo { trackId, status: String, missing: UInt32, inBatch: Bool }`
- `TourToSendInput { trackId, utcOffsetMin: Int32 }`
- `SendSummaryInfo { tours: [SentTourInfo], stopped: String? }`
- `SentTourInfo { trackId, status, missing: UInt32, error: String? }`
- `SendProgressInfo { trackId, index: UInt32, total: UInt32, phase: String, doneBytes: UInt64, totalBytes: UInt64 }`
- Fehler: `CoreError.Failed(code:message:)`, wie überall; `code` ist stabil, `message` nur für das Protokoll.

Phasen: `comparing`, `packing`, `uploading`, `importing`. `doneBytes` und `totalBytes` sind außer bei
`uploading` 0; dort ist `doneBytes` das, was Base bestätigt hat, und `totalBytes` die Größe des Pakets.
Trail soll nie durch `totalBytes` teilen, ohne es auf 0 zu prüfen. `index` zählt die Tour in der Liste ab 0, `total` ist deren Länge.

### Wie lange Aufrufe dauern, und Threads

Alle Methoden dürfen von jedem Thread kommen. Was das Netz oder die Platte nutzt, blockiert den
Thread: in `Task.detached`, nie auf dem Main-Thread. Es gibt keine Sperre, die Trail halten müsste.

| Aufruf | Wartet auf |
|---|---|
| `sendTours` | die ganze Übertragung: Sekunden bis Stunden (ein Paket von Gigabytes). Der Observer läuft auf diesem Thread. Gibt zurück, wenn alle Touren fertig oder gestoppt sind |
| `pairWithBase` | Base: ein `hello` und die Kopplungsanfrage, jede bis 5 s für den Namen, bis 5 s zum Verbinden und bis 120 s insgesamt. Hat Base einmal geantwortet, wird ein gescheiterter Versuch nach 1, 2 und 4 s wiederholt, jedes Mal mit neuem `hello`: insgesamt gut über 2 min. Eine Adresse, an der niemand antwortet, scheitert dagegen gleich im ersten Versuch (`transfer_unreachable`). Lässt sich nicht abbrechen. Schreibt die Datenbank |
| `unpairBase` | Datenbank und Löschen der Pakete: einen Moment |
| `refreshWaiting` | 1. **eine andere Auffrischung im selben Ordner**: Davor wartet der Aufruf, so lange sie braucht (Minuten sind möglich); das Warten endet mit `false`, sobald ein Senden oder eine Kopplung beginnt. 2. Bei laufendem `sendTours` oder laufender Kopplung: sofort `false`, ohne Anfrage. 3. Ohne Kopplung oder ohne wartende Tour: `false`, ohne Anfrage. 4. Sonst Anfragen an Base, je wartender Tour **mehrere**: eine zu einem neueren Upload, eine zum wartenden Upload (bei einer Tour aus einer früheren Kopplung stattdessen ein `compare`), und vor jeder, für die keine kürzlich bestätigte Sitzung da ist, ein `hello` (an beiden Adressen: Sendeadresse und Adresse der Karten). Jedes `hello` und jede Anfrage hat die Grenzen von `pairWithBase` (5 s Name, 5 s Verbinden, 120 s insgesamt), und nach einer Antwort von Base wird ein gescheiterter Versuch nach 1, 2 und 4 s wiederholt. Beginnt ein Senden oder eine Kopplung, endet sie nach einem Moment mit dem, was sie bis dahin erfahren hat |
| `tourTransfers`, `pairedBase` | nur Datenbank, kurz (warten nur auf andere kurze Zugriffe). `tourTransfers` ist ohne Kopplung leer |
| `outboxDir` | legt den Ordner an, nur Platte |
| `isPairCode` | nichts; reine Prüfung der Form |
| `pauseSending`, `cancelSending` | nichts, kehren sofort zurück, von jedem Thread und aus `onProgress` |

`pairWithBase` und `unpairBase` bei laufendem Senden: sofort `transfer_busy`, ebenso eine zweite
Kopplung gleichzeitig. `refreshWaiting` verdrängt nie ein Senden: Beginnt eines, bricht sie ab und
behält, was sie bis dahin erfahren hat. **Trail soll immer nur eine Auffrischung gleichzeitig laufen
lassen** (z. B. `listOpened()` nicht überlappen lassen, sondern einen laufenden Aufruf abwarten oder
den neuen verwerfen): Jede weitere blockiert sonst einen Thread, bis die vorige fertig ist.

`isPairCode` nimmt dieselbe Prüfung wie die Kopplung (Form des QR-Codes von Base: `zerogrid://pair?…`
mit allen Feldern genau einmal). Sie sagt nicht, ob Base den Code annimmt; der Code wird weder
zurückgegeben noch protokolliert. Die Adresse der Karten ist keiner.

### Pausieren und Abbrechen

- `pauseSending()` und `cancelSending()` gelten für das Senden, das **jetzt läuft**. Jeder Aufruf von
  `sendTours` bekommt eine neue Steuerung. Ohne laufendes Senden tun beide nichts, auch nicht für das
  nächste. `cancelSending()` gilt auch nach `pauseSending()`.
- **Ab wann:** von dem Moment an, in dem `sendTours` durchgelassen wurde, also bevor es die Kopplung liest
  und bevor es den ersten Fortschritt meldet. Ein Aufruf davor hat keine Wirkung (es läuft ja nichts), ein
  Aufruf danach gilt für dieses Senden: Er wirkt am nächsten Prüfpunkt des Kerns, also vor jeder Anfrage,
  zwischen den Stücken, beim Schreiben des Pakets und beim Warten zwischen zwei Versuchen. Kommt der
  Aufruf vor der ersten Prüfung, wird kein Fortschritt mehr gemeldet. Ausnahme: Importiert Base schon einen
  früheren Upload der ersten Tour, lässt der sich nicht abbrechen; dann wird `importing` gemeldet, bis sein
  Ergebnis da ist.
- Ein zweites `sendTours` (oder eine Kopplung), während eines läuft, scheitert sofort mit
  `transfer_busy` und ändert nichts am laufenden: Dessen Steuerung bleibt die eingetragene, und ein Senden,
  das endet, trägt nur die eigene aus. `pauseSending()` danach erreicht also noch das erste. Die
  Entscheidung fällt in `core-ffi` (`Gate`), weil `App::send_tours` selbst entscheidet, wer belegt ist.
- Pause: `stopped == "paused"`; Upload und Paket bleiben, das nächste `sendTours` setzt fort. Abbruch:
  `stopped == "cancelled"`; Upload und Paket werden gelöscht, das dauert bis zu 1 s länger, bevor
  `sendTours` zurückkehrt. Eine Tour, die Base gerade importiert, lässt sich nicht abbrechen; ihr Ergebnis
  wird abgewartet. Kam vorher eine Pause, endet das Warten mit `paused` (die Pause gilt noch, der Abbruch
  nicht). Ohne Pause hat `stopped` danach `cancelled`, wenn noch Touren folgen, und `nil`, wenn es die letzte
  war.
- **`onProgress`:** wird ohne irgendeine Sperre aufgerufen, auf dem Thread von `sendTours`, zwischen zwei
  Schritten. Der Observer darf jede Methode aufrufen. Es gilt: `pauseSending`, `cancelSending`,
  `tourTransfers`, `pairedBase`, `isPairCode`, `outboxDir` gehen normal. `sendTours`, `pairWithBase` und
  `unpairBase` scheitern sofort mit `transfer_busy`, und `refreshWaiting` gibt `false` ohne Anfrage
  zurück: Das Senden läuft ja, und der Kern verweigert es. Nichts davon wartet auf das Senden. Der Observer
  soll trotzdem kurz sein: Solange er läuft, geht der Upload nicht weiter. Für die Anzeige an den
  Main-Actor übergeben (Plan: höchstens 10-mal je Sekunde, der letzte Stand immer).
- Ungültige ID in `tours`: `track_id` vor allem anderen, nichts wird begonnen.
- Hintergrundzeit läuft ab: `pauseSending()` aufrufen (kehrt sofort zurück). Bis `sendTours` zurückkehrt,
  kann es noch etwas dauern (siehe offene Punkte).

### Status

`status` in `TourTransferInfo` und `SentTourInfo`:

| `status` | Bedeutung | Text in Trail (Task 10) |
|---|---|---|
| `not_sent` | Base hat die Tour (noch) nicht | „nicht gesendet“ |
| `sent` | Base hat alles, was es übernehmen kann | „gesendet“ |
| `incomplete` | Base konnte `missing` Fotos oder Notizen nicht übernehmen (sonst ist `missing` 0) | „Unvollständig gesendet“, in der Tour mit der Anzahl |
| `updates` | seit dem Senden gibt es etwas Neues für Base (Track, Foto, Notiz) | „Neues seit dem Senden“ |
| `waiting` | **Wartet:** Base fragt seinen Nutzer („Wartet“), die Antwort steht aus | „In Base bestätigen“ |
| `deleted_in_base` | die Tour wurde in Base gelöscht | „In Base gelöscht“ |

- `inBatch`: zählt die Tour beim Sammelsenden (`batch: true`)? `not_sent` und `updates` ja,
  `deleted_in_base`, `sent` und `incomplete` nein. Bei `waiting` nur, wenn es seit der Frage Neues gibt.
  Mit `batch: true` bleiben alle anderen Touren unberührt.
- **„Wartet“:** In Base liegt eine Rückfrage zu dieser Tour offen: „Track aus Trail übernehmen?“ (der Track
  hat sich geändert) oder „Neu anlegen?“ (die Tour wurde in Base gelöscht). Trail fragt Base nicht von
  allein. `refreshWaiting()` holt die Antwort; je nach Antwort wird der Status `sent`, `incomplete` oder
  `deleted_in_base`, oder die Tour wartet weiter. Hat sich die Tour seit der Frage geändert, folgt auf
  `sent` oder `incomplete` gleich `updates`. Ist der Upload ersetzt worden, gescheitert oder bei Base
  vergessen, gilt der Stand von davor wieder (`not_sent`, `updates` oder was das Senden zuvor ergeben
  hatte). Es gibt `true` zurück, wenn sich ein Status geändert hat. Plan: beim Öffnen der Liste, nur wenn eine Tour
  `waiting` ist (`testListOpenedAsksOnlyWhenWaiting`).
- **Nach erneutem Koppeln:** Der Status bleibt je Base erhalten. Gehörte eine Rückfrage zu einer früheren
  Kopplung (anderes Gerät in Base), kann Base sie nicht mehr diesem Gerät zuordnen. Sie endet nur, wenn
  Base inzwischen alles hat (`sent`) oder etwas Neueres gesendet wurde. Wurde die Tour in Base gelöscht und
  die Antwort war „Nein“, bleibt sie `waiting`, bis die Tour einmal von sich aus (einzeln, nicht im Sammeln)
  gesendet wird; dann fragt Base noch einmal.
- Eine neue Kopplung (auch mit derselben Base und einem neuen Code) und `unpairBase` verwerfen halb
  gesendete Uploads, nicht den Status der Touren. Der Status wird je Base gespeichert.

### Fehlercodes

`CoreError.Failed.code` bei `pairWithBase`, `unpairBase`, `refreshWaiting`, `tourTransfers`,
`sendTours` (nur wenn nichts begonnen werden konnte, oder wenn ein Status nicht lesbar ist, bevor eine Tour
ein Ergebnis hat; siehe unten). Der Code einer einzelnen Tour steht in `SentTourInfo.error`, der Grund fürs
Aufhören in `SendSummaryInfo.stopped` (auch `paused` und `cancelled`, die keine Fehler sind, und der Code
eines Fehlers beim Lesen eines Status, z. B. `storage`). Der Rust-Test `error_codes_are_stable` hält die Codes fest.

Mit Text in der Tabelle von Task 9 (der Kern erzeugt jeden davon):

| Code | Wann |
|---|---|
| `transfer_unreachable` | Base antwortet nicht oder lehnt die Verbindung ab, bevor sie in diesem Aufruf je geantwortet hat (Freigabe aus, falsche Adresse, Rechner aus). Bei `sendTours` zählen beide Adressen (Sendeadresse und Adresse der Karten). Danach prüft Trail, ob das lokale Netz verboten ist |
| `transfer_interrupted` | Base hat geantwortet, dann riss die Verbindung ab, oder Base war belegt, und alle Versuche (nach 1, 2 und 4 s) scheiterten. Der Stand bleibt, nochmal senden setzt fort |
| `paused` | nur in `stopped`: `pauseSending()` |
| `transfer_not_paired` | Trail ist nicht gekoppelt, oder Base kennt das Gerät nicht mehr (entfernt, neue Datenbank) |
| `transfer_wrong_base` | Unter der Adresse meldet sich eine andere Base (falsche Kennung oder Bestätigung beim Aufbau der Sitzung) |
| `transfer_base_full` | Base hat nicht genug freien Platz (Reserve 1 GiB). Stoppt auch die übrigen Touren |
| `export_no_space` | auf dem iPhone ist nicht genug Platz für das Paket |
| `transfer_version` | Trail und Base sprechen andere Protokollversionen |
| `transfer_pair_code` | `pairWithBase` bekam keinen Code von Base (Form falsch oder Adresse unbrauchbar; `isPairCode` sagt das vorher) |
| `transfer_pair_expired` | der Code ist abgelaufen (10 min), geschlossen oder von einem neueren ersetzt; auch wenn Base ihn nicht kennt. Auch, wenn Base zwischen dem Speichern des Geräts und der wiederholten Kopplungsanfrage neu startet (R10, sehr selten, nichts geht verloren): Der Nutzer koppelt mit einem neuen Code und entfernt das alte Gerät in Base. Auch bei `refreshWaiting` und `sendTours` (dort auch in `stopped`) durch ein unsigniertes 403 auf `hello`, auch von einem anderen Gerät unter der Adresse. Trail muss ihn dort behandeln (wie `transfer_not_paired`: neu koppeln) |
| `transfer_pair_used` | ein anderes Gerät hat den Code schon benutzt. Auch bei `refreshWaiting` und `sendTours` (dort auch in `stopped`): Ein unsigniertes 403 auf `hello` genügt, auch von einem anderen Gerät unter der Adresse. Trail muss ihn dort behandeln (wie `transfer_not_paired`: neu koppeln) |
| `transfer_rejected` | Base hat die Anfrage oder das Paket abgelehnt (Paket beim Import als kaputt erkannt, `bad_request`) |
| `cancelled` | nur in `stopped`: `cancelSending()`; keine Meldung zeigen |

Der Kern erzeugt jeden Code dieser Tabelle; keiner fehlt.

Nicht in der Tabelle von Task 9, also der allgemeine Text „Senden ist fehlgeschlagen.“ (Task 9 sagt
„alle anderen“):

| Code | Wann |
|---|---|
| `transfer_busy` | ein Senden oder eine Kopplung läuft schon (auch aus `onProgress`). Trail verhindert das selbst (`testOnlyOneSendAtATime`); sehen sollte man ihn nicht |
| `transfer_internal` | Base antwortet unverständlich, mit einem unbekannten Code oder gegen das Protokoll; auch wenn das Gerät keine Zufallswerte bekommt |
| `storage` | Fehler der Datenbank. Ein voller Speicher heißt `export_no_space`, aber nur beim Senden (und in `refreshWaiting`); `pairWithBase` und `unpairBase` melden dann `storage` |
| `export_failed` | das Paket konnte nicht geschrieben werden (kein Platzmangel) |
| `recording_active` | die Tour wird gerade aufgezeichnet; der Knopf gehört dort gar nicht hin |
| `track_id` | eine ID in `tours` ist keine Tour-ID (nur beim Aufruf, nichts begonnen) |
| `tour_package` | das fertige Paket ließ sich nicht wieder lesen (es wird nach dem Schreiben zum Berechnen der Merkmale geöffnet: kein gültiges ZIP, `tour.json` oder `track.gpx` fehlt, ist falsch oder größer als 256 MiB). Betrifft nur diese Tour |
| `gpx` | der Track ließ sich nicht als GPX schreiben (beim Bauen des Pakets) |
| `region_…` | beim Bauen des Pakets ließ sich das Höhenmodell einer installierten Region nicht lesen (ein Code aus `core-maps`: `region_io`, `region_archive` oder `region_elevation`) |

Welche Methode welche Codes liefern kann (aus den Funktionen im Kern und deren Aufrufen abgeleitet,
siehe Bericht):

| Methode | Codes |
|---|---|
| `pairWithBase` | `transfer_pair_code`, `transfer_pair_expired` (auch wenn Base den Code nicht kennt), `transfer_pair_used`, `transfer_unreachable`, `transfer_interrupted`, `transfer_wrong_base`, `transfer_version`, `transfer_rejected`, `transfer_internal`, `transfer_busy`, `storage`. Nie `transfer_not_paired` |
| `unpairBase` | `transfer_busy`, `storage` |
| `pairedBase`, `tourTransfers` | `storage` |
| `refreshWaiting` | `transfer_unreachable`, `transfer_interrupted`, `transfer_not_paired`, `transfer_wrong_base`, `transfer_version`, `transfer_base_full`, `transfer_rejected`, `transfer_internal`, `transfer_pair_used`, `transfer_pair_expired` (unsigniertes 403 auf `hello`, auch von einem anderen Gerät unter der Adresse), `storage`, `export_no_space` (ein Fehler wird nur gemeldet, wenn sich kein Status geändert hat). Nie `transfer_busy` und `transfer_pair_code` |
| `outboxDir`, `isPairCode`, `pauseSending`, `cancelSending` | werfen nichts |
| `sendTours`, der Aufruf selbst | `track_id`, `transfer_busy`, `transfer_not_paired`, `transfer_internal`, `storage`, `export_no_space`. Die beiden letzten kommen auch beim Lesen des Status am Ende: Hat bis dahin schon eine Tour ihr Ergebnis, wirft der Aufruf nicht, sondern gibt diese Ergebnisse zurück, mit dem Code in `stopped` (die Tour, deren Status sich nicht lesen ließ, fehlt dann); sonst wirft er den Fehler. **Nach einem geworfenen `sendTours` `tourTransfers()` neu laden:** Touren können trotzdem schon gesendet sein |
| `sendTours`, je Tour in `error` | `transfer_unreachable`, `transfer_interrupted`, `transfer_not_paired`, `transfer_wrong_base`, `transfer_version`, `transfer_base_full`, `transfer_rejected`, `transfer_internal`, `transfer_pair_used`, `transfer_pair_expired` (wie bei `refreshWaiting`; nie `transfer_busy` und `transfer_pair_code`), `export_no_space`, `export_failed`, `recording_active`, `tour_package`, `gpx`, `region_io`, `region_archive`, `region_elevation`, `storage` |

Beim Senden mehrerer Touren: Ein Fehler beendet auch die übrigen (`stopped` bekommt denselben Code), wenn er
mit `transfer_` beginnt, außer `transfer_rejected` und `transfer_internal`, und bei `export_no_space`. Alle
anderen Fehler (`recording_active`, `export_failed`, `tour_package`, `gpx`, `region_…`, `storage`, …)
betreffen nur ihre Tour. Ausnahme: Lässt sich der Status einer Tour nach dem Senden nicht lesen (z. B.
`storage`), endet das Senden, und `stopped` hat diesen Code; hatte noch keine Tour ein Ergebnis, wirft
`sendTours` ihn.

### Testserver

- **Im Rust-Test:** `crates/core-ffi/tests/transfer.rs` baut eine echte Base (`App`, `Receiver`,
  `ShareServer` auf `127.0.0.1:0`) in einem eigenen Ordner und koppelt Trail über den Code aus
  `Receiver::start_pairing`. Nichts wartet auf Zeit; Schleusen und Zeitgrenzen. Für weitere Fälle diese
  Vorlage nehmen (`core-share` bleibt nur Dev-Abhängigkeit von `core-ffi`).
- **Für die UI-Tests auf dem Mac:** `share-serve --data <neuer Ordner aus mktemp -d> --port <port> --pair`
  (`cargo run -p core-share --bin share-serve`) gibt `serving http://127.0.0.1:<port>/` und
  `pair <code>` aus und nimmt Touren an. **Der Code enthält die Adresse `127.0.0.1`:** Er taugt für
  `tour-send` und für Tests auf demselben Rechner, aber nicht für ein echtes iPhone im WLAN, das den Mac
  unter `127.0.0.1` nicht erreicht. Für das iPhone braucht es Base selbst mit „Gerät koppeln“. Der Code gilt
  einmal und 10 Minuten und enthält den Schlüssel:
  Er darf nicht ins Protokoll (nur an die Tests weitergeben). Jeder UI-Test braucht deshalb einen neuen
  Server mit neuem Ordner auf einem neuen Port (Plan, Task 10: ab `SHARE_PORT + 2`). Der Server lauscht auf
  allen Schnittstellen. Beenden mit der PID, die man selbst gestartet hat.
- **Als „iPhone“ ohne iPhone:** `tour-send --data <Ordner> [--pair <code>] [--import <tour.zip>]
  [--send-all] [--stop-after <bytes>]`; der Code lieber in `ZEROGRID_PAIR_CODE`. Mit `--stop-after`
  unterbricht es, ein zweiter Aufruf setzt fort. Jedes Programm bekommt einen eigenen Ordner aus
  `mktemp -d`, nie den Datenordner von Base. Ein leerer oder nur aus Leerzeichen bestehender `--data`-Wert
  wird von `tour-send` und `share-serve` abgelehnt, bevor etwas angelegt wird (sonst läge die Datenbank
  mit dem Schlüssel im aktuellen Ordner); trotzdem steht überall `"${VAR:?}"`. Die Blöcke sind für bash
  und zsh geschrieben, aber nur in bash geprüft (zsh war nicht installiert): Sie enthalten keine
  Kommentare und nichts, was zsh anders behandelt als bash. Zwei Terminals im Projektordner; die Befehle
  sind dieselben wie im README unter „Kommandozeile“. Jeder Block lässt sich als Ganzes einfügen.

Jeder Block unten ist ein Schritt, wird für sich kopiert (ohne den Text drumherum) und lässt sich als
Ganzes einfügen; Erklärungen stehen zwischen den Blöcken, weil Kommentare in einer interaktiven zsh nicht
gelten. Wer von vorn beginnt, führt zuerst die Blöcke „am Ende“ aus; sonst bleibt der alte Ordner, in dem
der Schlüssel liegt, auf der Platte. Läuft ein Block nach dem Einfügen nicht los, einmal Enter drücken
(nicht bei der Frage nach dem Code).

**Terminal 1 (Base).** Dieser Block legt den Ordner an und startet den Server. Er läuft im Vordergrund und
zeigt `serving …` und `pair …`:

```sh
ZEROGRID_TEST_BASE_DIR=$(mktemp -d)
cargo run -p core-share --bin share-serve -- --data "${ZEROGRID_TEST_BASE_DIR:?}" --port 18765 --pair
```

Strg-C beendet den Server. Erst danach, am Ende, den Ordner löschen (ein Befehl, der während des Servers
schon eingefügt wäre, ginge mit Strg-C verloren):

```sh
rm -rf "${ZEROGRID_TEST_BASE_DIR:?}"
unset ZEROGRID_TEST_BASE_DIR
```

**Terminal 2 („iPhone“).** Zuerst der Ordner:

```sh
ZEROGRID_TEST_PHONE_DIR=$(mktemp -d)
```

Dann koppeln und senden. Dieser Block prüft zuerst den Ordner und fragt dann nach dem Code. Erst wenn die
Zeile „Code einfügen, dann Enter …“ dasteht, den Code aus der Zeile `pair …` von Terminal 1 kopieren,
einfügen und Enter drücken; er wird nicht angezeigt. `--stop-after 1` hält an, sobald Base ein Byte
bestätigt hat:

```sh
(
  : "${ZEROGRID_TEST_PHONE_DIR:?}"
  printf 'Code einfügen, dann Enter (er wird nicht angezeigt): '
  read -r -s ZEROGRID_PAIR_CODE
  echo
  export ZEROGRID_PAIR_CODE
  cargo run -p core-share --bin tour-send -- --data "${ZEROGRID_TEST_PHONE_DIR:?}" \
    --import fixtures/tours/zugspitze-mini.zip --send-all --stop-after 1
)
```

Der Block läuft in einer Subshell `( … )`: Der Code steht nur dort in der Variablen. Er kommt weder in die
Befehlsliste (History) noch in die Argumentliste der Prozesse; solange die Programme laufen, steht er in
deren Umgebung, und derselbe Benutzer kann ihn dort lesen (`ps e`, `/proc/<pid>/environ`). Wenn die
Subshell endet, auch mit Strg-C, ist er weg; ein `unset` braucht es nicht. Jeder Aufruf mit dem Code koppelt
neu, deshalb bekommt der zweite Aufruf ihn nicht.

Ein zweiter Aufruf setzt das Unterbrochene fort:

```sh
cargo run -p core-share --bin tour-send -- --data "${ZEROGRID_TEST_PHONE_DIR:?}" --send-all
```

Am Ende den Ordner löschen:

```sh
rm -rf "${ZEROGRID_TEST_PHONE_DIR:?}"
unset ZEROGRID_TEST_PHONE_DIR
```

## Offen

- **Vor dem Merge:** Die Korrekturen 1 bis 3 sind auf dem Mac erledigt (siehe oben). Es fehlen noch ein
  Review der Korrekturen und der Abschluss des Reviews des ganzen Branchs (Task 11, Step 4). Den Trail-Teil hat Claude auf Linux gelesen, ohne eigenen
  Reviewer.
- **Erledigt auf Linux (2026-12-01, auf 7ad8530):** Task 11, Step 1: `cargo test --workspace` mit 1358
  bestandenen Tests, 0 Fehlern und 4 ignorierten, dazu Clippy, `cargo fmt` und der UI-Build. Alle Selbsttests
  aus Task 7 und `OUTDOOR_SELFTEST_SHARE` sind grün. Bei `CLOSE` (`saved`) steht der Text in der Datenbank.
- **Die 20 Mutationsprüfungen aus Task 5, erste Runde (2026-12-01):** Das alte Skript gab es nicht mehr, die
  Mutationen sind nach der Liste neu geschrieben. 17 fängt ein fehlschlagender Test. „setbacks not
  bounded“ fällt nur durch das Zeitlimit auf (`impossible_answers_end_the_sending` endet dann nicht).
  „current marks stored“ überlebte beim Bau des Pakets, wo beide Werte gleich sind. Beim Speichern des
  Ergebnisses fangen es zwei Tests. „no shutdown on stop“ überlebte: Kein Test prüfte, dass beim Stoppen
  auch die Verbindung endet. Das prüft jetzt `stopping_ends_the_connection`, der ohne `agent.shutdown()`
  scheitert.
- **Mobile und macOS gebaut?** Ja. Die CI des Draft-PR #21 lief auf b6795cc grün (`test`,
  `android-check` für drei Ziele, `ios-check`). Damit bauen `core-app` und `core-ffi` mit `ureq`,
  `hmac` und `getrandom` für Android und iOS. `core-share` mit `rustix` ist auf dem Mac gebaut und
  getestet (siehe „Erledigt (Mac)“). Lokal unter Linux fehlt weiter das Android-NDK.
- **CI (`.github/workflows/ci.yml`):** Sie läuft bei einem Push nur auf `main` und bei jedem Pull Request
  (`pull_request` ohne Einschränkung: geöffnet, neuer Commit, wieder geöffnet). Da es den Draft-PR #21
  gibt, startet jeder Push dieses Branchs die CI. Die Jobs: `test` (Ubuntu: Frontend bauen, `cargo fmt`, Clippy
  und `cargo test` für alles außer `vario-app` und `tauri-plugin-vario-sensors`, dann `core-routing` und
  `core-app` ohne Valhalla), `android-check` (`cargo check` für drei Android-Ziele, mit `core-app` und
  `core-ffi`, nicht mit `core-share`) und `ios-check` (macOS, `aarch64-apple-ios`, mit `core-app` und
  `core-ffi`). `core-share` baut also keine CI-Prüfung auf macOS.
- **Pause und Abbruch am Ende eines Pakets:** Beim Schreiben des Pakets wird zum Schluss synchronisiert
  (`fsync`). Das kann auf einem iPhone bei großen Paketen länger als 1 s dauern, ein Abbruch also länger als
  die 1 s, die der Kern für das Löschen vorsieht. Bei der Abnahme (bis etwa 250 MB) fielen Pause und
  Abbruch nicht auf. Die Zeit wurde nicht gemessen, Pakete ab 1 GB sind nicht getestet.
- **`Expect: 100-continue`:** Stücke werden immer so gesendet, damit eine Ablehnung bei 4 MiB nicht
  verloren geht. Bei der Abnahme ging das im WLAN zwischen iPhone und Base. Ob ein Repeater dazwischen
  war, ist nicht festgehalten; das ist also nicht eigens getestet.
- **Der Nutzer prüft:** „Code kopieren“ (`OUTDOOR_PAIR_CODE_COPY=1`) und wie die neuen Teile von Base aussehen
  und mit der Tastatur zu bedienen sind (Kopplungsdialog, Geräteliste, Meldung und Rückfragen).
- **Vor Trails Auslieferung (M3):** `Sender::result` fragt `Importing` ohne obere Grenze ab. Dazu kann ein
  Upload in Base nach Datenbankfehlern bei `Importing` bleiben; dann wartet `sendTours`, ohne dass es eine
  Grenze gibt. Beenden können es z. B.: eine Pause (ein Abbruch nicht), das Löschen der Tour in Trail, eine
  Anfrage, die am Ende scheitert, oder ein Neustart von Base, nach dem der Import fertig
  wird oder der Upload unbekannt ist.
- **Vor Trails Auslieferung (M2):** Eine ältere Rückfrage wird ersetzt, bevor der neuere Import noch
  scheitern kann. Es geht nichts verloren; wer noch einmal sendet, wird noch einmal gefragt.
- **Entschieden, Pflicht vor dem Server (M4):** `hello` (mit Geräte- und Installationskennung, ohne Schlüssel
  und Tourdaten) geht derzeit auch an die Adresse, von der die Karten geladen wurden, selbst wenn dort nicht
  Base antwortet. Für Meilenstein 2 bleibt das so. Bevor es den Server für Kartenpakete und Touren gibt,
  darf Trail Base nur noch unter Adressen suchen, die ausdrücklich zu ihr gehören.
- **Entschieden, im Heimnetz akzeptiert (R20):** Übernimmt ein anderes Gerät die Adresse von Base,
  unmittelbar nachdem sich Base mit dem Schlüssel ausgewiesen hat, kann es den Inhalt von höchstens einer
  Anfrage bekommen (höchstens 4 MiB), nie den einer zweiten. Das steht als Ausnahme im Entwurf und im README.
- **Entschieden (Verschlüsselung):** nicht in Meilenstein 2. Sie wird mit dem Server geplant und muss fertig
  sein, bevor Touren über das Internet gehen. Bis dahin darf Base aus dem Internet nicht erreichbar sein.
- Der FFI-Test `pause_that_arrives_as_the_call_begins_takes_effect` braucht zwei Prozessoren (sonst läuft er
  ohne Prüfung durch); er lief auf einem und auf zwei zugewiesenen Prozessoren sowie mehrfach auf allen
  grün. Er beweist die Zeit „ab dem Durchlassen“ nur, indem er nach einem Durchlauf sucht, in dem die Pause
  vor dem ersten Fortschritt ankam.
