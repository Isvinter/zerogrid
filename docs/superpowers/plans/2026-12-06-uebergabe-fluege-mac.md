# Übergabe Abgleich der Flüge an den Mac (Task 8, Ende Meilenstein 4)

Stand: 2026-12-06 · Branch `feature/flight-sync` (von `main`) · Plan
`docs/superpowers/plans/2026-12-06-flug-abgleich-meilenstein-4.md` · Entwurf
`docs/superpowers/specs/2026-12-04-konten-touren-abgleich-design.md` (Abschnitt „Beim Planen von
Meilenstein 4 ergänzt“)

Meilenstein 4 ist erst fertig, wenn Sky auf dem iPhone und Base Flüge über den echten Server
abgeglichen haben und die Prüfliste unten durch ist. Gemerged wird erst danach.

**Wichtig, vor allem anderen: Zuerst die Base mit dem Flugbuch aktualisieren und einmal abgleichen
lassen. Erst danach eine zweite Base am selben Konto anmelden.** Gleicht eine neue Base zuerst ab,
macht sie aus den Aufzeichnungen eigene, leere Flüge. Die Base mit dem Flugbuch gibt ihre
Aufzeichnungen dann an diese ab: Flüge doppelt, der Track im einen, Felder und Fotos im anderen.
Eine Sperre dagegen gibt es im Code noch nicht.

## Vorbereitung (auf dem Linux-Rechner mit Server und Base)

- **Zuerst sichern.** Ab diesem Meilenstein gilt ein Löschen von Flügen überall: in Sky gelöscht
  ist auch in Base weg, in Base gelöscht auch auf dem iPhone. Deshalb vor allem anderen:
  - **`~/zerogrid-server` sichern**, vor allem den Ordner `data` als Ganzes. Am sichersten
    kopiert man ihn, während der Server gestoppt ist (README, Abschnitt „Konten“).
  - **Den ganzen Datenordner von Base sichern**, mit beendetem Base (README, „Backup“): der
    Ordner, den Base wirklich benutzt (dort liegt `outdoor.sqlite`). Das ist unter Linux
    `~/.local/share/de.zeibig.zerogrid.base/`, oder der Ordner aus `OUTDOOR_DATA_DIR`, wenn Base
    so gestartet wird. Datenbank, `media/` und `flights/` gehören zusammen.
  - **Die Flüge von Sky sichern.** Das iPhone hat sonst keine Sicherung außer einem Backup des
    ganzen Geräts. Am einfachsten: iPhone am Mac, im Finder unter dem iPhone → Dateien → Sky den
    Ordner `flights` auf den Mac ziehen (oder ein Backup des ganzen iPhones machen).
- **Der Server bleibt, wie er ist.** Sein Programm hat sich in diesem Meilenstein nicht geändert
  (in `core-sync` kamen nur die Namen der neuen Arten und die Form ihres Inhalts dazu; der Server
  braucht beides nicht, für ihn ist der Inhalt JSON, das er aufhebt).
  Er muss **weder neu gebaut noch neu gestartet** werden. Bitte auch nicht mit `--release` über
  `target/release/zerogrid-server` bauen, solange er von dort läuft. Sein Ordner `data` ändert
  sich nicht im Aufbau; es kommen nur Einträge der Arten `recording` und `flight` und IGC-Dateien
  dazu.
- **Base aus diesem Branch als Release bauen.** `git fetch`, `git checkout feature/flight-sync`,
  dann `(cd apps/base/ui && pnpm install && pnpm build)` und `cargo build --release -p
  zerogrid-base` (baut nur Base, das Serverprogramm bleibt unberührt). Starten wie gewohnt,
  z. B. `target/release/zerogrid-base`.
- **Base migriert beim ersten Start auf Schema 12.** Die Migration ergänzt nur (Spalten und eine
  kleine Tabelle für den Abgleich der Flüge); vorhandene Zeilen ändern sich nicht. Ein älteres
  Base startet danach auf diesen Daten nicht mehr, deshalb die Sicherung.
- **Beim ersten Start holt Base einmal alles neu.** Die erste Runde geht durch alle Einträge des
  Kontos; Dateien (Tracks, Fotos, Pläne) werden dabei nicht neu geladen. Danach lädt Base seine
  Flüge (die IGC-Dateien und die Einträge im Flugbuch) auf den Server; dort muss genug Platz sein.
- **Das iPhone ist das einzige Sky, das mit dem echten Server abgleicht.** Kein Desktop-Sky am
  echten Server anmelden: Seine simulierten Flüge kämen ins echte Konto und damit ins Flugbuch.
- **Trail braucht keinen neuen Build.** Trail sieht Flüge nicht; es lässt die neuen Arten aus.
- **Eine früher in Base gelöschte Aufzeichnung, die Sky noch hat, kommt in Base zurück**
  (Prüfung 3). Alte Löschungen gelten nicht nachträglich. Was weg soll, danach noch einmal
  löschen; dann ist es **überall** weg, auch auf dem iPhone.
- **Das Startguthaben des Flugbuchs** („Ändern“ bei der Summe) wird nicht abgeglichen; es bleibt
  eine Einstellung dieses Rechners.
- Das Repository ist öffentlich: in Fehlerberichten keine echten Namen, Adressen oder Schlüssel;
  als Beispielnamen `alex` und `kim`.

## Was unter Linux geprüft wurde und was nicht

**Geprüft (Linux):** `cargo test` für den ganzen Workspace (2316 Tests grün), darunter
`sky-sync` und `vario-app`. Der Selbsttest des Abgleichs in Base (`OUTDOOR_SELFTEST_SYNC`, 27
Schritte) prüft Flüge mit einem zweiten Gerät. Das Desktop-Sky lief mit Konto gegen einen
echten `zerogrid-server` in einem Wegwerf-Ordner: Anmelden mit der Rückfrage („Der eine Flug auf
diesem Gerät gehört künftig zum Konto ‚Alex‘ und wird mit dem Server abgeglichen.“), eine Runde,
das Zeichen „✓ abgeglichen“, Löschen über die Liste (am Server danach gelöscht) und „Start“
während einer Runde (Sky läuft nach etwa 0,1 s, keine halbe Datei). Davor lädt der Selbsttest die
Seite neu, während die Rückfrage offen ist: Danach ist Sky abgemeldet, und am Server liegt kein
Flug.

**Nicht geprüft, nur am Mac und auf dem iPhone möglich:**

- **Sky für iOS wurde nie gebaut.** Auch `cargo check -p sky-sync` für iOS lief nicht (`ring`
  braucht Xcode); die CI prüft es erst mit dem Push.
- **`apps/sky/plugins/vario-sensors/ios/Sources/VarioSensorsPlugin.swift`:** Der Scanner lässt
  jetzt auch `zerogrid://invite` und `zerogrid://login` durch (eine Zeile und ihr Kommentar).
  Nicht übersetzt; ohne diese Zeile käme „Code scannen“ nie mit einem Code zurück.
- **Backup:** dass der Ordner `sync` vom iOS-Backup ausgenommen ist (wie `transfer`).
- **Hintergrund:** dass der Wechsel in den Hintergrund eine Runde abbricht (dasselbe Ereignis
  `Focused(false)` wie beim Senden an Base).
- **Wege, die unter Linux nur gelesen, nicht ausgeführt wurden:** „Nein“ auf die Rückfrage, ein
  Code mit einem anderen Server („Server … verwenden?“), eine Einladung mit neuem Passwort,
  „Abmelden“ mit dem zweiten Tippen, ein Flug vom Server, der in die offene Flugliste kommt, und
  die Zustände „Server nicht erreichbar“, „Dieses Gerät wurde abgemeldet“ und „Bitte Datum und
  Uhrzeit des Geräts prüfen“.
- **Base:** Der Hinweis „Die Aufzeichnung wird noch geholt …“ in einem offenen Flug hat keinen
  Selbsttest.

## Was neu ist

- **Sky:** In den Einstellungen unter „ZeroGrid Server“ der Abschnitt **Konto** (er erscheint,
  wenn der Server dort Konten hat): Anmeldename, Passwort, **Anmelden**, **Code scannen**,
  **Einladungscode** mit **Neues Passwort** und **Einlösen**. Angemeldet: Name, Stand,
  **Jetzt abgleichen**, **Abmelden**. In der Flugliste mit Konto je Flug „✓ abgeglichen“,
  „↑ wartet“, „– nicht abgeglichen“ oder „! Problem“, neben dem Stand des Sendens an Base.
  Löschen mit Konto sagt „Noch einmal tippen: löscht den Flug überall, auch im Flugbuch in
  Base.“ Die Logik steht in der neuen Crate `crates/sky-sync`, die Kommandos in
  `apps/sky/src-tauri/src/sync.rs`.
- **Base:** Flüge haben in der Liste dasselbe Zeichen wie Touren. Aufzeichnungen vom Server
  kommen wie eine importierte Datei ins Flugbuch, mit denselben Rückfragen. Löschen eines Flugs
  sagt mit Konto „Er wird auch am Server und in Sky gelöscht.“ „Konto entfernen“ zählt Flüge
  nur noch, wenn sie nicht am Server sind.
- Alles Weitere: README, Abschnitt „Flüge im Abgleich“.

## Schritte auf dem Mac

1. **Branch holen und prüfen.** `git fetch`, `git checkout feature/flight-sync`. Zur Sicherheit
   `cargo test -p sky-sync -p vario-app`, dann `cargo check -p sky-sync --target
   aarch64-apple-ios`. Scheitert eines davon: die Meldung wörtlich notieren.
2. **Sky für das iPhone bauen und installieren**, wie in `docs/sky/ios-test.md`, Abschnitt 3.
   Swift-Fehler in `VarioSensorsPlugin.swift` beheben und jede Korrektur notieren.
3. **Server und Base:** der laufende Server, unverändert; Base aus diesem Branch (siehe
   Vorbereitung), angemeldet als das eigene Konto (in dieser Liste `alex`). Unter
   „ZeroGrid Server“ in Sky steht die Adresse des echten Servers (wie seit den Karten vom
   Server).

## Prüfliste

Nach jedem Schritt das Ergebnis eintragen (bestanden / nicht bestanden / nicht geprüft und was zu
sehen war). Vor Prüfung 2 in Base unter „Touren“ den Filter „Flüge“ wählen und die Summe (Zahl
der Flüge und Flugzeit) notieren.

1. **Sky baut auf dem Mac ohne Änderung; ohne Konto ist alles wie vorher.** Aufzeichnen, die
   Flugliste, Löschen, Koppeln und „Neue an Base senden“ / „An Base senden“ gehen wie bisher.
   Ohne Konto steht an keinem Flug ein Zeichen des Abgleichs.
   - Ergebnis: grün
2. **„Konto“ erscheint; Anmelden mit „Code scannen“.** In Base: Name oben rechts → „Konto“ →
   „Gerät hinzufügen“ (QR-Code, gilt 10 Minuten). In Sky: Einstellungen → „Konto“ →
   „Code scannen“, den QR-Code scannen. Sky fragt auf der Seite, z. B. „Die 12 Flüge auf diesem
   Gerät gehören künftig zum Konto ‚Alex‘ und werden mit dem Server abgeglichen.“ mit „Ja“ und
   „Nein“. Die Zahl nennt die Flüge mit erkanntem Start; Flüge ohne erkannten Start zählen nicht
   mit. „Ja“ tippen.
   - Danach steht dort „Alex (alex)“, zuerst „Abgleich läuft …“, dann „✓ abgeglichen gerade
     eben“.
   - Zugleich prüft das die Swift-Zeile im Scanner: Kommt kein Code zurück, liegt es dort.
   - Ergebnis:
3. **Erster Abgleich: jeder Flug, der schon in Base ist, bleibt ein Flug.** Nach der ersten Runde
   von Sky und der nächsten von Base (höchstens etwa eine Minute; sonst in Base „Konto“ →
   „Jetzt abgleichen“):
   - In Base kein zweiter Flug; die Summe unter „Flüge“ ist dieselbe wie vorher notiert; Felder
     im Reiter „Flugbuch“ unverändert.
   - Keine Rückfrage über der Liste in Base, die es vorher nicht gab.
   - In Sky steht bei den Flügen „✓ abgeglichen“, in Base der Haken „Am Server“.
   - Ausnahme: Ein Flug, der früher in Base gelöscht wurde und dessen Datei noch in Sky lag, ist
     wieder in Base. Bitte notieren, welche das sind. Wer ihn wieder löscht, löscht ihn jetzt
     auch auf dem iPhone.
   - Ergebnis: grün, allerdings waren auf sky keine flüge mehr, die ich in base gelöscht hatte, deswegen konnte ich den punkt nicht testen.
4. **Flüge, die Base aus einer Datei hat und Sky nicht, erscheinen in Skys Liste.** Gibt es keinen
   solchen Flug, einen anlegen: in Base die erfundene Testdatei `fixtures/flights/sky.igc` aus
   dem Repository importieren (ein Flug vom 14.11.2026). Nach einer Runde von Base und einer von
   Sky („Jetzt abgleichen“) steht er in Sky mit „✓ abgeglichen“.
   - Die Summe unter „Flüge“ in Base ist damit um einen Flug höher, bis er in Prüfung 6 wieder
     gelöscht ist. Beim Löschen nur diesen Testflug anfassen.
   - Ist die Flugliste in Sky offen, während er ankommt, erscheint er ohne Neuladen.
   - Ergebnis: grün
5. **Neuer Flug: nach „Stop“ erscheint er ohne Zutun in Base.** Sky lädt ihn gleich nach „Stop“
   hoch; Base holt ihn mit seiner nächsten Runde (etwa eine Minute). In Sky steht kurz
   „↑ wartet“, dann „✓ abgeglichen“.
   - Ein Flug braucht einen erkannten Start. Herumgehen reicht dafür nicht; ein Flug ohne
     erkannten Start bleibt „– nicht abgeglichen“, und Tippen darauf zeigt „Kein Start erkannt –
     lässt sich einzeln an Base senden“. Auch das ist ein gültiges Ergebnis.
   - Ohne echten Flug: Prüfung 5 als „nicht geprüft“ eintragen. Für Prüfung 6 reicht der
     Testflug `sky.igc` aus Prüfung 4. Einen simulierten Flug gibt es dafür nicht, weil kein
     Desktop-Sky am echten Server angemeldet wird (siehe Vorbereitung).
   - Ergebnis: nicht geprüft, da kein echter flug. mit einem echten flug kann ich aber nur die "sky"-seite testen, da ich auf dem landeplatz keinen zugriff auf base habe. der test mit einem flug ohen erkannte landung war grün ("kein start erkannt - lässt sich einzeln an base senden") 
6. **Flug in Sky löschen → in Base weg; Flug in Base löschen → in Sky weg.** Nur Testflüge
   nehmen (aus Prüfung 4 und 5).
   - In Sky: „Löschen“ → „Wirklich löschen?“ mit dem Hinweis „Noch einmal tippen: löscht den Flug
     überall, auch im Flugbuch in Base.“ → innerhalb von 3 s noch einmal tippen. In Base ist der Flug nach der nächsten Runde weg,
     samt Eintrag im Flugbuch.
   - In Base: Flug löschen; die Rückfrage endet mit „Er wird auch am Server und in Sky
     gelöscht.“ In Sky ist er nach „Jetzt abgleichen“ (oder beim nächsten Öffnen) weg.
   - Gibt es nur einen Testflug: in Base `sky.igc` noch einmal importieren, „Neu anlegen“, und
     ihn dann in der anderen Richtung löschen. Der Flug kommt dabei als neuer Flug zurück, auch in
     Sky (unter Linux mit einem Test geprüft). Danach ist die Summe wieder die vorher notierte.
   - Ergebnis: grün
7. **„Start“ während „Jetzt abgleichen“: Sky startet sofort.** Am besten, während viel zu tun ist
   (etwa gleich nach dem ersten Anmelden): „Jetzt abgleichen“ und sofort „Start“. Das Vario läuft
   ohne Verzögerung; die Runde hört von selbst auf. Nach „Stop“ macht die nächste Runde weiter.
   In der Dateien-App liegt im Ordner `flights` keine halbe Datei.
   - Ein neuer Flug in der Liste gehört nicht zum Ergebnis. Ohne erkannten Start speichert Sky
     eine Aufzeichnung nur, wenn sie sich mehr als 200 m vom ersten Punkt entfernt oder ihre
     GPS-Höhe um mehr als 50 m geändert hat; sonst verwirft Sky sie beim „Stop“. Das war schon
     vorher so. Bei schlechtem GPS-Empfang kann dieselbe Runde durch die Wohnung deshalb einmal
     einen Flug hinterlassen und einmal nicht.
   - Ergebnis: grün
8. **Hintergrund und Server weg.**
   - App in den Hintergrund und zurück: Sky arbeitet weiter, der Stand stimmt.
   - Server nicht erreichbar: am iPhone den Flugmodus ein oder WLAN aus (den Server nicht
     anhalten). „Jetzt abgleichen“ zeigt „Server nicht erreichbar“.
   - Danach wieder erreichbar: Es geht von selbst weiter. Nach einem Fehler wartet Sky 1 Minute,
     nach weiteren länger (bis 10 Minuten); „Jetzt abgleichen“ geht sofort.
   - Ergebnis: grün
9. **Base → „Konto“ → Geräte: das iPhone steht dort als Sky.** Mit seinem Namen, darunter
   „Sky · seit … · zuletzt …“. Dort „Abmelden“ („… abmelden? Das Gerät kann danach nicht mehr
   auf dein Konto zugreifen.“) → Sky zeigt nach der nächsten Runde („Jetzt abgleichen“)
   „Dieses Gerät wurde abgemeldet“, darunter wieder die Felder zum Anmelden. Die Flüge bleiben
   alle in der Liste.
   - Ergebnis: grün
10. **Abmelden in Sky, wieder anmelden: nichts doppelt.** „Abmelden“ → „Wirklich abmelden?“ mit
    dem Hinweis „Noch einmal tippen: abmelden. Die Flüge bleiben auf diesem Gerät.“ → innerhalb
    von 3 s noch einmal tippen. Dann wieder anmelden (die Rückfrage kommt wieder; „Ja“). In Sky und
    in Base kein Flug doppelt, die Summe in Base unverändert. In Base unter Geräte steht das
    iPhone einmal (das alte Gerät ist weg).
    - Ergebnis: grün
11. **Sky-Schalter „Region ausblenden“ und die Sprachen der Karte bleiben unberührt** (kurzer
    Blick; offen aus früheren Vorhaben): Eine Region lässt sich in der Liste „Regionen“ mit
    „Anzeigen“ aus- und einblenden, die Karte zeigt die Namen wie vorher.
    - Ergebnis: grün
12. **Wege, die unter Linux nur gelesen wurden** (je kurz):
    - „Nein“ auf die Rückfrage beim Anmelden: Sky ist danach wieder abgemeldet, kein Flug hat
      ein Zeichen, nichts geht an den Server.
    - Nennt ein Code einen anderen Server als den unter „ZeroGrid Server“ (etwa die Adresse im
      VPN statt im Heimnetz): „Server … verwenden?“ mit „Die Adresse wird unter „ZeroGrid Server“
      eingetragen.“ Nur prüfen, wenn es sich so ergibt. Eine andere Adresse dort meldet Sky ab.
    - Einladung mit neuem Passwort (freiwillig, im Zweifel überspringen): `zerogrid-server
      --config … user invite alex` am echten Server setzt beim Einlösen ein neues Passwort für das
      echte Konto und beendet alle anderen offenen Codes. In Sky den Code in „Einladungscode“,
      dazu „Neues Passwort“, „Einlösen“; also dasselbe Passwort wie bisher wählen. Angemeldete
      Geräte bleiben angemeldet. Ohne neues Passwort sagt Sky „Den Code gibt es nicht. Für eine
      Einladung bitte auch ein neues Passwort eingeben.“
    - „Bitte Datum und Uhrzeit des Geräts prüfen“ nicht absichtlich herbeiführen (eine falsch
      gestellte Uhr kann Änderungen falsch datieren); nur notieren, falls es erscheint.
    - Ergebnis: erster punkt grün, die restlichen 3 nicht getestet (uhrzeit am handy oder desktop habe ich nicht verändert, alles war synchron, keine entsprechende message).  
13. **Kein Flug doppelt in Sky.** Nach dem ersten Abgleich hat die Flugliste in Sky keine Datei,
    deren Name auf „-2“ endet (etwa `2026-…-2.igc`), die es vorher nicht gab. Ein Flug ohne
    erkannten Start, der früher einzeln an Base gesendet wurde, steht genau einmal in der Liste,
    mit „✓ abgeglichen“.
    - Ergebnis: grün
14. **App schließen, während die Rückfrage beim Anmelden offen ist.** Anmelden, bei „Die … Flüge
    auf diesem Gerät gehören künftig zum Konto …“ weder „Ja“ noch „Nein“ tippen, sondern die App
    ganz schließen (in der App-Übersicht nach oben wischen). Wieder öffnen: Sky ist abgemeldet,
    unter „Konto“ stehen die Felder zum Anmelden, kein Flug hat ein Zeichen, in Base kam nichts
    an. Unter Linux mit einem Neuladen der Seite geprüft, nicht mit einem echten Beenden.
    - Ergebnis: grün
15. **Base: „Die Aufzeichnung wird noch geholt …“.** Ist ein Flug in Base offen, dessen
    Aufzeichnung noch nicht da ist, steht das unter der Karte statt der Flugdaten. Das Fenster
    ist kurz; nur notieren, falls es zu sehen war.
    - Ergebnis: nicht getestet, bzw. gesehen. ist das nur in dem kurzn moment zu sehen wo base zwar schon nen flug drin hat der in diesem moment von sky übertragen wird, dieser in exakt diesem moment geöffnet ist, wo der track noch nicht vollständig übertragen ist? spielt sich das nich im 1- oder 2-stellingen milisec-bereich ab? 
    - Antwort: Mit einer Base ist der Hinweis praktisch nie zu sehen. Ein Flug aus Sky entsteht in
      Base erst, wenn seine Datei da ist. Der Hinweis betrifft den Flugbuch-Eintrag einer zweiten
      Base, dessen Aufzeichnung hier noch fehlt: meist für die Dauer eines Downloads, länger nur,
      wenn die andere Base die Datei noch nicht hochgeladen hat oder die Runde unterbrochen wird.
16. **Der Ordner `sync` ist nicht sichtbar und nicht im Backup.** In der App „Dateien“ unter Sky
    gibt es keinen Ordner `sync` (er liegt in „Application Support“, nicht in Dokumente). Für das
    Backup wie bei `transfer` am 2.12.: Backup auf den Mac und ein Blick ins Abbild, oder eine
    kleine Debug-Ausgabe von `URLResourceValues.isExcludedFromBackup`.
    - Ergebnis: grün, kein sync-ordner unter dateien für zerogrid sky
17. **Fehler als Liste zurück nach Linux**, mit Schritt, erwartetem und tatsächlichem Verhalten,
    und jede Korrektur am Swift-Code.
    - Ergebnis: gab keine compilerfehler beim bau der app auf dem mac

## Offene Punkte, die nur das Gerät beantwortet

- **Hintergrund:** Ob iOS beim Wechsel in den Hintergrund und beim Sperren `Focused(false)`
  zuverlässig sendet, ist für das Senden an Base geprüft, für den Abgleich nicht. Kommt es nicht,
  liefe eine Runde im Hintergrund weiter, bis iOS die App anhält.
- **Name des Geräts:** Sky meldet sich mit dem Namen an, den iOS nennt (Prüfung 9 zeigt ihn).
- **Wann die Zeichen wechseln:** Die offene Flugliste liest sich neu, wenn eine Runde etwas
  geändert hat. Ein Zeichen kann bis zum Ende der laufenden Runde „↑ wartet“ zeigen.
- **Eine Datei vom Server, die Sky nicht lesen kann,** zählt als „Eintrag mit Problem“. Eine
  regelmäßige Runde holt sie nicht noch einmal; „Jetzt abgleichen“ versucht es einmal je Tippen.
- **Eine Löschung in Sky, während der Server das Gerät abgemeldet hat** (Prüfung 9), geht nicht
  mit in die neue Anmeldung; der Flug kommt dann vom Server zurück.
