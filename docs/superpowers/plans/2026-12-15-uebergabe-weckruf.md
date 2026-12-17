# Übergabe Nachrichten, Meilenstein 5 (Weckruf über Apple): Server und Trail

Stand: 2026-12-16 · Branch `feature/messages-wakeup` (von `main`) · Plan
`docs/superpowers/plans/2026-12-15-nachrichten-meilenstein-5-weckruf.md` · Entwurf
`docs/superpowers/specs/2026-12-15-nachrichten-weckruf-design.md` · Versuch vorher: Branch
`spike/apple-weckruf`

Eine neue Nachricht erscheint auf dem iPhone als Mitteilung mit Namen und Text, auch wenn Trail
weggewischt und das iPhone gesperrt ist. Über Apple geht dabei nur ein Weckruf ohne Inhalt: Titel
„ZeroGrid“, Text „Neue Nachricht“ und eine Zufallszahl. Name und Text holt eine kleine Erweiterung
von Trail selbst beim Server, durchs VPN. Erreicht sie ihn nicht, bleibt es bei „Neue Nachricht“.
Antippen öffnet das Gespräch. Base und Sky ändern sich nicht und müssen nicht neu gebaut werden.

Reihenfolge: (a) Server ausrollen, mit Sicherung und Schlüsselprobe, (b) Branch auf GitHub,
(c) Trail am Mac bauen und testen, (d) Prüfliste. Gemerged wird erst danach.

**Wichtig: Der neue Swift-Code wurde unter Linux geschrieben und nie für iOS gebaut.** Das gilt auch
für die neue Erweiterung `ZeroGridTrailWake`. Übersetzungsfehler sind zu erwarten: beheben und jede
Korrektur notieren (Datei, Zeile, was geändert wurde).

**Der Branch liegt bisher nur auf dem Linux-Rechner.** Für (a) reicht das: Gebaut wird dort, auf den
Server kommt nur das fertige Programm. Für (c) muss der Branch auf GitHub sein. Wann er gepusht wird,
entscheidest du; vorher findet der Mac ihn nicht.

In dieser Datei stehen absichtlich keine echten Adressen, Namen, Kennungen oder Schlüssel. `alex`
steht für dein eigenes Konto, `kim` für das Testkonto, `lea` für ein drittes Konto. Platzhalter:

| Platzhalter | Was du einsetzt |
|---|---|
| `<server>` | der Rechner zu Hause, wie du ihn mit `ssh <server>` erreichst |
| `<adresse>` | seine Adresse mit Port, wie unter „Verbindungen → Server“ (z. B. `192.0.2.45:8770`) |
| `<schlüssel-id>` | die zehn Zeichen der Schlüssel-ID bei Apple; sie stehen auch im Dateinamen `AuthKey_<schlüssel-id>.p8` |
| `<team-id>` | die zehn Zeichen deiner Team-ID (Apple-Entwicklerkonto → „Membership details“) |

Wo so ein Platzhalter steht, deinen Wert einsetzen, ohne die spitzen Klammern. Die App-Kennung von
Trail, `de.zeibig.zerogrid.trail`, steht schon im Repository und ist nicht geheim; sie bleibt, wie
sie ist.

| Rechner in dieser Datei | Was er ist |
|---|---|
| **Linux-Rechner** | dein Rechner mit dem Repository und Base |
| **`<server>`** | der Surface zu Hause; du erreichst ihn vom Linux-Rechner mit `ssh <server>` |
| **Mac** | der Rechner mit Xcode |

## Gesamtprüfung unter Linux

Gelaufen am 2026-12-16 auf dem Stand `9624376` (letzter Code-Commit des Branches; danach kamen nur
diese Doku, die auskommentierte Vorlage `[apple]` in `apps/server/server.example.toml` und `*.p8` in
`.gitignore` dazu; diese beiden Dateien waren bei den Läufen schon so).

| Prüfung | Ergebnis |
|---|---|
| `cargo fmt --check` | ohne Befund |
| `cargo clippy --workspace --all-targets -- -D warnings` | ohne Befund |
| `cargo test --workspace` | bis zum Ende gelaufen, Exit 0: 3040 bestanden, 0 gescheitert, 4 übersprungen (als `ignored` markiert) |
| musl-Bau `cargo build --release -p zerogrid-server --target x86_64-unknown-linux-musl` | `static-pie linked`, etwa 9,4 MiB |
| `node --test apps/base/ui/tests/*.test.mjs` | 76 bestanden, 0 gescheitert |
| `pnpm typecheck`, `pnpm build` (in `apps/base/ui`) | beide ohne Fehler |
| Selbsttest `OUTDOOR_SELFTEST_MESSAGES=1` | `"ok":true`, alle Schritte `true`, auch die `live_…` |
| Selbsttest `OUTDOOR_SELFTEST_SYNC=<adresse>` (mit Testserver, wie im README) | `"ok":true` |
| Selbsttest `OUTDOOR_SELFTEST_ACCOUNTS=<adresse>` (mit Testserver) | `"ok":true` |
| `swiftc -parse` über alle Swift-Dateien von Trail und Sky | 208 Dateien ohne Fehler |
| Linux-Läufe der Swift-Tests dieses Meilensteins | 65 bestanden, 0 gescheitert, dreimal hintereinander (11 `WakePreviewTests`, 28 `WakeControllerTests`, 15 `OpenPagesTests`, 9 `WakeNoticesTests`, 2 `WakeTidyTests`) |

Die Selbsttests von Base kennen keinen Weckruf: Base bekommt in diesem Meilenstein nur einen neuen
Fehlercode. Sie zeigen, dass Nachrichten, Abgleich und Konten mit dem neuen Server wie bisher laufen. Die
Linux-Läufe der Swift-Tests früherer Meilensteine (zuletzt 230 Fälle) lagen in Wegwerf-Ordnern
früherer Sitzungen und liefen diesmal nicht mit. Von den bestehenden Dateien mit Tests ändert dieser
Meilenstein `AttachmentRules.swift` (wann ein Antippen im Gespräch wartet), `AttachmentTexts.swift`
und `LiveTexts.swift` (Wörter aus der gemeinsamen Liste `AttachmentWords`). Ihre Tests
(`AttachmentRulesTests` mit einem neuen Fall, `AttachmentTextsTests`, `MessageTextsTests`,
`LiveTextsTests`) laufen nur am Mac.

### Nach der letzten Korrekturrunde

Am 2026-12-16 kamen Korrekturen an Server und Trail dazu (Protokollzeilen zu Apple, Anmelden
desselben iPhones unter neuer Gerätekennung, Start ohne Konto, Antippen über „Live-Standort senden“
aus der Leiste und über dem Teilen-Blatt, das Festhalten im Gespräch). Danach liefen noch einmal:

| Prüfung | Ergebnis |
|---|---|
| `cargo fmt --all --check` | ohne Befund |
| `cargo clippy --workspace --all-targets -- -D warnings` | ohne Befund |
| `cargo test -p zerogrid-server -p core-sync -p core-app -p core-ffi` | Exit 0: 1521 bestanden, 0 gescheitert, 2 übersprungen |
| musl-Bau wie oben | `static-pie linked`, etwa 9,4 MiB |
| `swiftc -frontend -parse` über alle Swift-Dateien von Trail | 206 Dateien ohne Fehler |
| Linux-Läufe der Swift-Tests | 69 bestanden, 0 gescheitert, dreimal hintereinander (11 `WakePreviewTests`, 28 `WakeControllerTests`, 19 `OpenPagesTests`, 9 `WakeNoticesTests`, 2 `WakeTidyTests`) |
| `SystemAlerts` gegen Attrappen von UIKit | übersetzt und gelaufen: 7 von 7 Fällen richtig |

Die Selbsttests von Base liefen dabei nicht noch einmal; Base hat sich nicht geändert.

## Was geprüft ist und was nicht

Das gilt für die einzelnen Aufgaben, jeweils beim Bauen. Die Linux-Prüfungen von Swift liefen in
Wegwerf-Ordnern außerhalb des Repositorys; sie gehören nicht zum Branch.

**Gelaufen (Linux):**

- **Server:** Tests über HTTP gegen einen nachgebauten Apple-Dienst (HTTP/2 ohne TLS) mit drei bis
  vier Konten und einem zur Laufzeit erzeugten Schlüssel. Darin: wer geweckt wird und wer nicht,
  genau der Inhalt, der hinausgeht, ein hängender Apple-Dienst (Senden bleibt gleich schnell),
  Wiederholungen, ungültige Kennzeichen, die Vorschau mit fremdem Schlüssel, fremder, alter oder
  gelöschter Nachricht, gesperrte Konten, entfernte Geräte, kein Schlüssel und keine Kennung im Log.
  Seit der letzten Korrekturrunde auch: die Zeilen im Protokoll, wenn Apple einen Weckruf nicht
  annimmt (aufgegeben, abgelehnt, Gerät unbekannt), je mit ihrer Uhr und ohne Kennzeichen, und dass
  dasselbe iPhone unter einer neuen Gerätekennung mit seinem alten Vorschau-Schlüssel angenommen
  wird.
  Ein fehlender oder kaputter Schlüssel hält das Programm an, die Befehle für Konten gehen trotzdem.
- **Kern und Schnittstelle zu Swift:** Anmelden und Zurücknehmen beim Server, der Schalter, die
  Fehlercodes bis nach Swift.
- **Reine Swift-Dateien und Controller:** die Erweiterung ohne iOS-Teile (`WakePreview`, Wörter der
  Anhänge), `WakeController` (Erlaubnis, Anmelden, Schalter, Abmelden), `WakeNotices`, `WakeTidy`
  und `OpenPages` (welche Seite ein Antippen aufhält). `Combine` und `Security` waren dabei
  Attrappen.

**Nur typgeprüft, gegen von Hand geschriebene Attrappen** von UIKit, UserNotifications, Security
und einem kleinen Teil von SwiftUI: `AppDelegate.swift` (mit `SystemWake`, `SystemAlerts`; die
Prüfung von `SystemAlerts` lief dabei auch),
`WakeStore.swift`, `NotificationService.swift` (die Erweiterung) und der SwiftUI-Teil von
`OpenPages.swift`, dazu die neuen Zeilen in `ChatPage.swift` und `Live/LiveViews.swift` als
Abschrift. Das findet Tippfehler und falsche Typen. Es zeigt nicht, dass Apples
Schnittstellen wirklich so sind.

**Nur die Schreibweise** (`swiftc -parse`): alles Übrige, vor allem `ZeroGridTrailApp.swift`,
`MapScreen.swift`, `ChatPage.swift`, `AccountView.swift` (der Schalter) und jede Seite, die sich mit
`openPage` meldet.

**Nie gebaut oder gelaufen:** die Erweiterung als Ziel in Xcode, `project.yml` mit `xcodegen`
(nur als YAML gelesen), die Signatur, die echte TLS-Verbindung des Servers zu Apple, eine echte
Mitteilung an Trail.

## Was neu ist

**Am Server**

- Ein neuer Abschnitt `[apple]` in `server.toml` mit dem Schlüssel für Apples Dienst. Ohne ihn läuft
  der Server wie bisher, ohne Weckruf.
- Mit ihm meldet `GET /api/v1/status` zusätzlich `"wake":true` und `"wake_topic":"de.zeibig.zerogrid.trail"`.
  Trail fragt nur dann nach der Erlaubnis, wenn diese Kennung zu seiner eigenen passt.
- Kommt eine Nachricht in das Konto eines **anderen** Mitglieds, weckt der Server dessen
  angemeldete iPhones, nebenher: Der Absender wartet nie auf Apple. Auch Beginn und vorzeitiges Ende
  eines Live-Standorts wecken. Nicht geweckt wird bei wiederholter Sendung, Lesestand, Löschen,
  nachkommenden Dateien, Tourfotos, auf den eigenen anderen Geräten und für gesperrte Konten.
- Antwortet Apple nicht, versucht es der Server nach 5 Sekunden, 30 Sekunden und 4 Minuten noch
  einmal, dann gibt er auf. Eine Mitteilung kann deshalb bis zu etwa 5 Minuten zu spät kommen. Was
  dabei schiefgeht, steht im Protokoll (siehe „Bekannt und hingenommen“, 10).
- **Schema 5:** Der Server legt beim ersten Start zwei neue Tabellen an. Danach startet das alte
  Programm mit diesem `data` nicht mehr.

**In Trail**

- **Erlaubnis:** Trail fragt beim ersten Öffnen von „Nachrichten“, nie beim Start. Hat Trail die
  Erlaubnis schon (von der Navigation), fragt es nicht, sondern meldet sich gleich an.
- **Schalter** unter **Einstellungen → Konto**, unter „Bilder in voller Auflösung senden“:
  „Mitteilungen bei neuen Nachrichten“, voreingestellt an, darunter „Apple erfährt nur, dass und
  wann eine Nachricht kam.“ Hat iOS die Erlaubnis nicht, steht dort „In den iPhone-Einstellungen
  ausgeschaltet“ und der Knopf „Einstellungen öffnen“. Kennt der Server keinen Weckruf oder weckt er
  eine andere App, fehlt die Zeile. **Neu beim Bauen:** Wurde iOS noch nie gefragt, fragt das Einschalten des Schalters.
- **Die Mitteilung:** oben der Name, darunter der Text. Ohne Text steht dort die Art des Anhangs
  wie in der Liste der Gespräche: „📷 Bild“, „📍 Kartenpunkt“, „Route“, „Tour“, „📍 Live-Standort“,
  „Live-Standort beendet“. Erreicht die Erweiterung den Server nicht binnen 15 Sekunden, steht dort
  „ZeroGrid“ und „Neue Nachricht“.
- **Antippen** öffnet das Gespräch, „Neue Nachricht“ die Liste, auch wenn Trail dabei erst startet.
  Seiten, die nur etwas zeigen (Statistik, Packliste, Ausrüstung, Module, „Routen von Base“, ein Foto
  oder Bild groß, die Kartenseite einer Nachricht), schließen sich von selbst. Bei Seiten mit Eingabe,
  bei Kamera, Fotoauswahl, laufender Sprachnotiz, **jeder offenen Rückfrage**, dem Teilen-Blatt von
  iOS („Als GPX teilen“) und „Live-Standort senden“ (auch aus der Leiste) kommt das Gespräch erst,
  wenn du sie schließt. Ein Entwurf im offenen Gespräch bleibt.
- **Trail vorn:** Keine Mitteilung, wenn das Gespräch offen ist oder der Hinweis „Kim: …“ zu sehen
  sein kann (Karte und Blatt). Verdeckt eine andere Seite den Hinweis, kommt ein Banner ohne Ton.
- **Aufräumen**, nur solange Trail vorn ist: Mitteilungen eines gelesenen Gesprächs verschwinden
  nach Trails nächstem Abgleich, auch wenn du es in Base gelesen hast. „Neue Nachricht“ verschwindet,
  sobald Trail vorn ist.
- **Abmelden, Kontowechsel, entzogener Zugang:** Trail löscht seinen Eintrag im Schlüsselbund und
  seine Mitteilungen und meldet sich bei Apple ab, auch ohne Netz. Ein Start ohne Konto tut dasselbe.

## (a) Den Server ausrollen

**Beim ersten Start hebt der Server seine Datenbank auf Schema 5. Das alte Programm startet danach
nicht mehr. Zurück geht es nur mit der Sicherung aus Schritt 5.**

### Vorbereitung: der Schlüssel

Den Schlüssel hast du beim Versuch angelegt (Apple-Entwicklerkonto → „Certificates, Identifiers &
Profiles → Keys“, mit „Apple Push Notifications service (APNs)“). Gibt es ihn nicht, dort jetzt einen
anlegen (fragt Apple nach der Umgebung, beide nehmen: Test und Produktion). Die Datei heißt
`AuthKey_<schlüssel-id>.p8`. **Apple lässt sie nur einmal herunterladen.** Bewahre eine Kopie an
einem sicheren Ort auf (Passwort-Manager oder verschlüsselter Stick), nie im Repository-Ordner und
nie in `data` am Server. Ist sie verloren, legst du bei Apple einen neuen Schlüssel an und trägst
seine ID ein.

Liegt die Datei nur am Mac, bringe sie zuerst auf den Linux-Rechner, in deinen persönlichen Ordner
(`~/AuthKey_<schlüssel-id>.p8`), z. B. mit einem USB-Stick. Nicht über einen Cloud-Dienst.

**Welche Kopien bleiben:** Am Ende gibt es genau zwei: die Datei in `/etc/zerogrid/` auf
`<server>` (die braucht der Server) und **eine** Kopie am sicheren Ort. Jede andere Kopie (im
persönlichen Ordner des Linux-Rechners, im Ordner „Downloads“ am Mac, auf `<server>` außerhalb von
`/etc/zerogrid/`) wird gelöscht, aber **erst, wenn die Kopie am sicheren Ort da ist**: Apple gibt
die Datei kein zweites Mal heraus. Wie das geht, steht in Schritt 10.

### Schritte

1. **Bauen und hinüberkopieren** (**Linux-Rechner**):

   ```sh
   cd ~/Coding/zerogrid
   git checkout feature/messages-wakeup
   cargo build --release -p zerogrid-server --target x86_64-unknown-linux-musl
   file target/x86_64-unknown-linux-musl/release/zerogrid-server
   scp target/x86_64-unknown-linux-musl/release/zerogrid-server <server>:
   scp ~/AuthKey_<schlüssel-id>.p8 <server>:
   ```

   In der Ausgabe von `file` muss `static-pie linked` stehen. Der Doppelpunkt am Ende der beiden
   letzten Zeilen gehört dazu.

2. **Anmelden** (**Linux-Rechner**). Danach gelten die Befehle auf `<server>`, bis du `exit`
   eingibst:

   ```sh
   ssh <server>
   ```

3. **Den Schlüssel ablegen und prüfen, ob der Dienst ihn lesen kann** (auf **`<server>`**). Der
   Server läuft dabei noch:

   ```sh
   sudo install -m 0640 -o root -g zerogrid AuthKey_<schlüssel-id>.p8 /etc/zerogrid/
   sudo ls -l /etc/zerogrid/AuthKey_<schlüssel-id>.p8
   sudo -u zerogrid head -c 27 /etc/zerogrid/AuthKey_<schlüssel-id>.p8; echo
   rm AuthKey_<schlüssel-id>.p8
   ```

   Die zweite Zeile zeigt `-rw-r----- 1 root zerogrid`. Die dritte zeigt nur die erste Zeile der
   Datei, `-----BEGIN PRIVATE KEY-----`, nichts Geheimes. Steht dort `Permission denied`, stimmt
   Besitzer oder Gruppe nicht: die erste Zeile wiederholen. Die letzte Zeile löscht nur die Kopie in
   deinem persönlichen Ordner auf dem Server.

4. **Die Schlüsselprobe** (auf **`<server>`**). Sie fragt Apple einmal je Umgebung mit einem
   erfundenen Geräte-Kennzeichen, ob der Schlüssel für Trail gilt. Es geht keine Mitteilung an ein
   Gerät. Prüfen, dass es `openssl` und `curl` gibt:

   ```sh
   openssl version
   curl --version | head -1
   ```

   Fehlt eines: `sudo apt install openssl curl`. Dann Zeile für Zeile (beim `sudo` in der Zeile
   mit `S=` fragt der Server nach deinem Passwort):

   ```sh
   KEY=/etc/zerogrid/AuthKey_<schlüssel-id>.p8
   KID=<schlüssel-id>
   TEAM=<team-id>
   b64() { openssl base64 -e -A | tr -- '+/' '-_' | tr -d =; }
   H=$(printf '{"alg":"ES256","kid":"%s"}' "$KID" | b64)
   C=$(printf '{"iss":"%s","iat":%s}' "$TEAM" "$(date +%s)" | b64)
   S=$(printf %s "$H.$C" | sudo openssl dgst -binary -sha256 -sign "$KEY" | b64)
   FAKE=$(printf '%064d' 0)
   curl -sS --http2 -w '  HTTP %{http_code}\n' -H "authorization: bearer $H.$C.$S" -H "apns-topic: de.zeibig.zerogrid.trail" -H "apns-push-type: alert" -H "apns-priority: 10" -d '{"aps":{"alert":{"title":"ZeroGrid","body":"Neue Nachricht"}}}' "https://api.sandbox.push.apple.com/3/device/$FAKE"
   curl -sS --http2 -w '  HTTP %{http_code}\n' -H "authorization: bearer $H.$C.$S" -H "apns-topic: de.zeibig.zerogrid.trail" -H "apns-push-type: alert" -H "apns-priority: 10" -d '{"aps":{"alert":{"title":"ZeroGrid","body":"Neue Nachricht"}}}' "https://api.push.apple.com/3/device/$FAKE"
   ```

   Die erste `curl`-Zeile fragt die Testumgebung (gilt für Trail aus Xcode), die zweite die
   Produktion (gilt später für TestFlight). Dieselbe Art zu signieren hat beim Versuch funktioniert;
   nachlesen lässt sie sich auf dem **Linux-Rechner** mit
   `git show spike/apple-weckruf:spikes/apple-weckruf/senden.sh`.

   | Antwort | Bedeutung |
   |---|---|
   | `{"reason":"BadDeviceToken"}  HTTP 400` | **Gut.** Der Schlüssel gilt in dieser Umgebung für Trail; nur das erfundene Kennzeichen ist falsch, wie gewollt. |
   | `InvalidProviderToken` (HTTP 403) | Schlüssel, Schlüssel-ID oder Team-ID passen nicht zusammen. Werte prüfen. |
   | `BadEnvironmentKeyInToken` (HTTP 403) | Der Schlüssel gilt in dieser Umgebung nicht. Bei Apple nachsehen, für welche Umgebung der Schlüssel angelegt ist. |
   | `TopicDisallowed` (HTTP 400) | **Vor (c) Schritt 4 zu erwarten:** Für Trails Kennung ist bei Apple „Push Notifications“ noch nicht eingeschaltet; das macht Xcode erst dort. Sonst: Der Schlüssel gilt nicht für Trails Kennung, etwa weil er zu einem anderen Team gehört. |
   | `ExpiredProviderToken` (HTTP 403) | Die Uhr des Servers geht falsch: `timedatectl` zeigen lassen. |
   | `TooManyProviderTokenUpdates` (HTTP 429) | Die Probe lief zu oft hintereinander. 20 Minuten warten. |
   | kein `HTTP` am Ende, nur eine Fehlermeldung von `curl` | Der Server erreicht Apple nicht (Netz, Namensauflösung). |

   **Weiter nur, wenn die Testumgebung `BadDeviceToken` oder `TopicDisallowed` meldet.**
   `TopicDisallowed` heißt hier am ehesten, dass Trails Kennung bei Apple noch kein „Push
   Notifications“ hat. Das schaltet Xcode erst in (c) Schritt 4 ein; der Rest von (a) geht trotzdem.
   Die Probe wird nach (c) Schritt 4 wiederholt und muss dann `BadDeviceToken` melden. Meldet nur die
   Produktion etwas anderes, darfst du ebenfalls weitermachen: Trail aus Xcode nutzt die
   Testumgebung. Notiere es für später (TestFlight). Danach die Variablen löschen:

   ```sh
   unset KEY KID TEAM H C S FAKE
   ```

5. **Dienst stoppen, `data` sichern, die Sicherung prüfen** (auf **`<server>`**):

   ```sh
   sudo systemctl stop zerogrid-server
   sudo mkdir -p -m 0700 /var/backups/zerogrid
   sudo test -e /var/backups/zerogrid/vor-weckruf.tar && echo "GIBT ES SCHON" || sudo tar -C /var/lib/zerogrid -cf /var/backups/zerogrid/vor-weckruf.tar data
   sudo tar -tf /var/backups/zerogrid/vor-weckruf.tar > /dev/null && echo ok
   sudo ls -l /var/backups/zerogrid/vor-weckruf.tar
   ```

   Die zweite Zeile legt den Ordner der Sicherungen an, falls die tägliche Sicherung noch nie lief;
   einen vorhandenen lässt sie, wie er ist. **Nur weitermachen, wenn `ok` dasteht** und die Größe zu
   deinen Daten passt. Sonst die Datei
   löschen und die Schritte wiederholen, solange Schritt 7 noch nicht gemacht ist.

   Steht da `GIBT ES SCHON`, hast du schon gesichert. Ist das von einem früheren Versuch, seit dem der
   alte Server wieder lief, die Datei löschen und neu sichern. War Schritt 7 aber schon gemacht,
   **nicht** neu sichern: Dann enthielte die Datei die neue Datenbank.

   Den Namen bitte so lassen: Die tägliche Sicherung löscht nach etwa sieben Tagen alles, was
   `data-….tar` heißt; `vor-weckruf.tar` bleibt.

6. **Altes Programm und alte Einstellungen aufheben, `[apple]` eintragen** (auf **`<server>`**):

   ```sh
   sudo test -e /usr/local/bin/zerogrid-server.vor-weckruf || sudo cp -p /usr/local/bin/zerogrid-server /usr/local/bin/zerogrid-server.vor-weckruf
   sudo test -e /etc/zerogrid/server.toml.vor-weckruf || sudo cp -p /etc/zerogrid/server.toml /etc/zerogrid/server.toml.vor-weckruf
   sudo ls -l /usr/local/bin/zerogrid-server.vor-weckruf /etc/zerogrid/server.toml.vor-weckruf
   sudo grep -c '^\[apple\]' /etc/zerogrid/server.toml
   ```

   Die ersten beiden Zeilen kopieren nur, wenn es die Kopie noch nicht gibt: Auch wenn du den Schritt
   wiederholst, bleibt das Alte erhalten. Die dritte zeigt beide Kopien. Die letzte Zeile muss `0`
   zeigen. Zeigt sie `1`, steht `[apple]` schon drin: die nächsten Befehle **nicht** ausführen,
   sondern die Werte mit `sudo nano /etc/zerogrid/server.toml` prüfen. Bei `0`, Zeile für Zeile (die
   dritte Zeile ist lang; sie ist ein einziger Befehl):

   ```sh
   KID=<schlüssel-id>
   TEAM=<team-id>
   printf '\n[apple]\nkey_file = "/etc/zerogrid/AuthKey_%s.p8"\nkey_id = "%s"\nteam_id = "%s"\ntopic = "de.zeibig.zerogrid.trail"\n' "$KID" "$KID" "$TEAM" | sudo tee -a /etc/zerogrid/server.toml > /dev/null
   sudo tail -n 7 /etc/zerogrid/server.toml
   unset KID TEAM
   ```

   Die Ausgabe von `tail` endet mit diesen Zeilen, mit deinen Werten:

   ```text
   [apple]
   key_file = "/etc/zerogrid/AuthKey_<schlüssel-id>.p8"
   key_id = "<schlüssel-id>"
   team_id = "<team-id>"
   topic = "de.zeibig.zerogrid.trail"
   ```

   `[apple]` muss am Ende der Datei stehen, nach allen Zeilen wie `listen = …` und `data = …`; mit
   `tee -a` ist das so. `data` muss gesetzt sein, wie bei dir schon seit den Konten: Ohne `data`
   weckt der Server nicht.

7. **Ersetzen und starten** (auf **`<server>`**):

   ```sh
   sudo install -m 0755 zerogrid-server /usr/local/bin/
   sudo systemctl start zerogrid-server
   systemctl status zerogrid-server --no-pager
   ```

   In der letzten Ausgabe steht `active (running)`.

8. **Prüfen** (auf **`<server>`** oder am **Linux-Rechner**):

   ```sh
   curl http://<adresse>/api/v1/status
   ```

   Die Antwort muss **`"wake":true`** und **`"wake_topic":"de.zeibig.zerogrid.trail"`** enthalten,
   dazu wie bisher `"messages":true`, `"attachments":true` und `"live":true`. Direkt nach dem Start
   kann die Abfrage ein paar Sekunden lang scheitern. Steht dort `"wake":false`, fehlt `[apple]`
   oder `data`; fehlt `wake` ganz, läuft noch die alte Datei.

   **Startet der Dienst nicht**, steht der Grund in

   ```sh
   sudo journalctl -u zerogrid-server -n 50 --no-pager
   ```

   - `cannot read the Apple key /etc/zerogrid/AuthKey_….p8: …`: Die Datei fehlt, oder der Dienst
     darf sie nicht lesen (Schritt 3). `… is not an Apple key (a P-256 key in PKCS#8 PEM)`: Die Datei
     ist keine `.p8` von Apple oder beschädigt. In beiden Fällen steht **direkt davor noch
     `listening on …`**. Das heißt nicht, dass er läuft: Er beendet sich gleich danach, und systemd
     versucht es alle 5 Sekunden neu. Den Inhalt des Schlüssels schreibt er nie ins Protokoll.
   - `missing entry "apple.key_id"` (oder ein anderer Eintrag): Eine Zeile in `[apple]` fehlt.
   - `database schema … is newer …`: Es läuft noch ein altes Programm.

   Die Befehle für Konten (`user list` usw.) gehen auch dann, wenn nur der Schlüssel nicht lesbar
   ist.

9. **Abmelden vom Server:** `exit`.

10. **Übrige Kopien des Schlüssels löschen.** Zuerst prüfen, dass die Kopie am sicheren Ort da und
    lesbar ist (z. B. den Stick anstecken und die Datei mit einem Texteditor öffnen: Die erste Zeile
    ist `-----BEGIN PRIVATE KEY-----`). Erst dann, auf dem **Linux-Rechner**:

    ```sh
    rm ~/AuthKey_<schlüssel-id>.p8
    ssh <server> 'ls ~/*.p8'
    ```

    Die zweite Zeile muss `No such file or directory` melden: Die Kopie im persönlichen Ordner auf
    `<server>` hat Schritt 3 schon gelöscht. Zeigt sie doch eine Datei, mit
    `ssh <server> 'rm ~/AuthKey_<schlüssel-id>.p8'` löschen. Liegt die Datei noch im Ordner
    „Downloads“ am **Mac** und ist sie dort nicht deine Kopie am sicheren Ort, im Terminal des Macs:

    ```sh
    rm ~/Downloads/AuthKey_<schlüssel-id>.p8
    ```

    **Nicht löschen:** `/etc/zerogrid/AuthKey_<schlüssel-id>.p8` auf `<server>` und die Kopie am
    sicheren Ort.

Die Firewall muss nicht geändert werden: Die Vorlage `apps/server/deploy/nftables.conf.example`
lässt alles hinaus (`policy accept` in `output`). Der Server baut die Verbindung zu Apple selbst
auf, Port 443 nach außen.

Bis Trail neu ist, ändert sich für die Apps nichts. Ein älteres Trail meldet sich nicht an und
bekommt keine Mitteilungen.

### Zurück zum alten Programm

**Gefahrlos ist das nur, solange seit Schritt 7 noch kein Gerät abgeglichen hat**, also vor allem,
wenn der neue Server gar nicht erst startet. Base, Trail und Sky gleichen von allein ab, sobald sie
den Server erreichen.

**Hat schon ein Gerät abgeglichen, bitte erst fragen, nicht zurückgehen.** Der Grund:

- Der Server nummeriert alle Änderungen. Jedes Gerät merkt sich die letzte Nummer, die es gesehen
  hat, und fragt nur nach höheren. Die Sicherung ist älter und zählt ab ihrem Stand weiter. Neue
  Änderungen bekommen dann Nummern, die ein Gerät für schon gesehen hält: **Sie kommen dort nicht
  an, ohne Fehlermeldung.**
- Was seit der Sicherung abgeglichen wurde (Touren, Routen, Flüge, Nachrichten, Lesestand), fehlt
  am Server. Die Geräte schicken es nicht noch einmal, denn für sie ist es schon oben.
- Einen sicheren Weg, ein Gerät alles neu holen zu lassen, gibt es bisher nicht. **Das Konto nicht
  von einem Gerät entfernen**: Das löscht dort auch, was am Server fehlt.

Willst du nur den Weckruf abschalten, geht das ohne Sicherung: `[apple]` mit `sudo nano
/etc/zerogrid/server.toml` entfernen (die Zeilen löschen oder mit `#` davor) und
`sudo systemctl restart zerogrid-server`. Der neue Server läuft dann ohne Weckruf weiter
(`"wake":false`), alles andere bleibt.

Wenn es wirklich zurückgehen soll, auf **`<server>`**, Zeile für Zeile, und bei einer
Fehlermeldung anhalten:

```sh
sudo systemctl stop zerogrid-server
sudo tar -tf /var/backups/zerogrid/vor-weckruf.tar > /dev/null && echo ok
sudo mv -T /var/lib/zerogrid/data /var/lib/zerogrid/data.neu
sudo tar -C /var/lib/zerogrid -xpf /var/backups/zerogrid/vor-weckruf.tar
sudo install -m 0755 /usr/local/bin/zerogrid-server.vor-weckruf /usr/local/bin/zerogrid-server
sudo cp -p /etc/zerogrid/server.toml.vor-weckruf /etc/zerogrid/server.toml
sudo systemctl start zerogrid-server
systemctl status zerogrid-server --no-pager
curl http://<adresse>/api/v1/status
```

Nach der zweiten Zeile muss `ok` dastehen. Die alten Einstellungen (sechste Zeile) braucht es, weil
das alte Programm den Abschnitt `[apple]` nicht kennt und sonst nicht startet. Scheitert das
Entpacken (vierte Zeile), die Daten des neuen Servers zurückholen und ihn wieder starten; das alte
Programm ist dann noch nicht eingesetzt:

```sh
sudo mv -T /var/lib/zerogrid/data /var/lib/zerogrid/data.halb
sudo mv -T /var/lib/zerogrid/data.neu /var/lib/zerogrid/data
sudo systemctl start zerogrid-server
```

`data.halb` ist nur der halb entpackte Rest; gibt es noch kein `data`, scheitert die erste Zeile,
das macht nichts. Hat alles geklappt: Am Ende läuft der Dienst (`active (running)`), und die Antwort
enthält `"live":true`, aber kein `wake`. `data.neu` aufheben: Darin steht alles, was seit dem
Ausrollen dazukam. **Nur `.vor-weckruf` nehmen:** `.vor-live` und ältere passen nicht zu dieser
Sicherung. Das neue Trail zeigt am alten Server keinen Schalter und bekommt keine Mitteilungen;
alles andere geht weiter.

## (b) Branch auf GitHub

Erst danach findet ihn der Mac. Wann, entscheidest du. Auf dem **Linux-Rechner**:

```sh
cd ~/Coding/zerogrid
git push -u origin feature/messages-wakeup
```

## (c) Trail am Mac

### Vorbereitung

- Der Server meldet `"wake":true` (Schritt 8 oben). Am **Mac**, mit eingeschaltetem VPN:

  ```sh
  curl http://<adresse>/api/v1/status
  ```

- **Keine neue Datenbank in Trail.** Trail bleibt auf Schema 16, der Abgleich auf Stufe 6. Zurück auf
  den Build von Meilenstein 4 geht.
- **Die Geräte:** **iPhone** mit `alex`, **Simulator** mit `kim`, **Base** mit `alex`. Alles gegen den
  echten Server. Kein Testkonto auf dem iPhone.
  - **Mitteilungen im Simulator:** Der Simulator bekommt echte Mitteilungen von Apple, wenn der Mac
    einen Apple-Chip hat (Testumgebung). Kommt dort trotzdem keine an, die Schritte mit Mitteilungen
    im Simulator als „nicht geprüft“ notieren; die wichtigen Schritte laufen auf dem iPhone.
  - Ist `kim` im Simulator nicht mehr angemeldet, auf **`<server>`** einen neuen Code holen:

    ```sh
    sudo -u zerogrid /usr/local/bin/zerogrid-server --config /etc/zerogrid/server.toml user invite kim
    ```

    Dann im Simulator **Einstellungen → Verbindungen → Server → „Adresse eingeben“** mit
    `<adresse>`, danach **Konto** → „Einladungscode eingeben“.
  - **`apps/trail/scripts/test.sh` setzt die App im Simulator zurück.** Erst alle Tests laufen lassen,
    dann `kim` anmelden.
  - `lea` (drittes Konto, aus Meilenstein 4) wird in Schritt 15 als zweites Gespräch auf dem iPhone
    gebraucht. Gibt es noch kein Gespräch zwischen `alex` und `lea`, schreib Lea aus Trail einmal
    „Hallo“.
- **Auf dem iPhone:** Fokus und „Nicht stören“ aus. Unter **Einstellungen von iOS → Mitteilungen →
  Vorschauen zeigen** ist meist „Wenn entsperrt“ eingestellt: Dann zeigt der gesperrte Bildschirm
  nur „ZeroGrid Trail“ ohne Name und Text, bis Face ID dich erkennt. Für die Prüfliste dort für die
  Dauer der Tests „Immer“ wählen und danach zurückstellen, oder den Text nach dem Entsperren ablesen.
- **Die Versuchs-App „Weckruf-Versuch“** vom iPhone löschen (lange auf das Symbol drücken → „App
  entfernen“ → „App löschen“). Sie wird nicht mehr gebraucht.
- Das Repository ist öffentlich: in Fehlerberichten und Bildschirmfotos keine echten Namen, Adressen,
  Kennzeichen oder Schlüssel.

### Schritte auf dem Mac

Alles im Ordner des Repositorys.

1. **Branch holen:**

   ```sh
   git fetch
   git checkout feature/messages-wakeup
   ```

   Kennt Git den Branch nicht, fehlt er noch auf GitHub.

2. **Den Kern bauen.** Ohne diesen Schritt passt nichts zusammen:

   ```sh
   apps/trail/scripts/build-core.sh
   grep -n "func pushServer\|func pushRegister\|func pushUnregister\|func pushWanted\|func pushSetWanted" apps/trail/Generated/outdoor_core.swift
   ```

   Der zweite Befehl muss alle fünf Namen finden. Fehlt einer, ist das der erste Fehler, den es zu
   melden gilt.

3. **Projekt erzeugen und nachsehen, ob `xcodegen` Dateien ändert:**

   ```sh
   (cd apps/trail && xcodegen generate)
   git status --short apps/trail
   ```

   Neu ist das Ziel `ZeroGridTrailWake` (die Erweiterung). Drei Dateien darin wurden unter Linux von
   Hand im Format von `xcodegen` geschrieben: `apps/trail/ZeroGridTrailWake/Info.plist`,
   `apps/trail/ZeroGridTrail/ZeroGridTrail.entitlements` und
   `apps/trail/ZeroGridTrailWake/ZeroGridTrailWake.entitlements`. Zeigt `git status` eine davon als
   geändert (`M`), **gilt die Fassung von `xcodegen`**: behalten und committen, Datei für Datei:

   ```sh
   git diff apps/trail
   git add apps/trail/ZeroGridTrailWake/Info.plist apps/trail/ZeroGridTrail/ZeroGridTrail.entitlements apps/trail/ZeroGridTrailWake/ZeroGridTrailWake.entitlements
   git commit -m "Take xcodegen's version of the plist files of Trail"
   ```

   (Nur die Dateien nennen, die `git status` als geändert zeigt.) Den Unterschied (`git diff`) bitte
   in das Ergebnis kopieren.

4. **Signatur prüfen.** Das Projekt öffnen und das echte iPhone als Ziel wählen:

   ```sh
   open apps/trail/ZeroGridTrail.xcodeproj
   ```

   In Xcode links das Projekt „ZeroGridTrail“ anklicken, dann nacheinander die zwei Ziele, je Reiter
   **„Signing & Capabilities“**:

   - **ZeroGridTrail:** „Automatically manage signing“ an, dein Team, kein roter Fehler. Darunter
     stehen **„Push Notifications“** und **„Keychain Sharing“** mit der Gruppe
     `de.zeibig.zerogrid.trail.shared`.
   - **ZeroGridTrailWake:** dasselbe Team, kein roter Fehler, **„Keychain Sharing“** mit derselben
     Gruppe. „Push Notifications“ braucht die Erweiterung nicht; steht es dort trotzdem, schadet es
     nicht.

   Xcode meldet die Kennungen `de.zeibig.zerogrid.trail` und `de.zeibig.zerogrid.trail.wake` dabei
   selbst bei Apple mit diesen Fähigkeiten an, wie beim Versuch. Steht ein roter Fehler da, zuerst
   „Try Again“; hilft das nicht, den Wortlaut ins Ergebnis schreiben und hier anhalten. Meldet Xcode,
   dass ein „Personal Team“ keine Push Notifications kann, ist das falsche Team gewählt.

   **Danach die Schlüsselprobe wiederholen.** Erst jetzt hat Trails Kennung bei Apple „Push
   Notifications“. Auf dem **Linux-Rechner** `ssh <server>`, dann auf **`<server>`** die Zeilen aus
   (a) Schritt 4 von `KEY=…` bis `unset …` noch einmal. Die Testumgebung (erste `curl`-Zeile) muss
   jetzt **`BadDeviceToken`** melden. Meldet sie noch `TopicDisallowed`, ein paar Minuten warten und
   noch einmal; bleibt es dabei, gehört der Schlüssel zu einem anderen Team als Trail: hier anhalten
   und den Wortlaut ins Ergebnis schreiben. Zum Schluss `exit`.

5. **Bauen und testen,** in dieser Reihenfolge, damit ein Fehler klein bleibt. Schon der erste Befehl
   baut die ganze App samt Erweiterung; die Übersetzungsfehler kommen also dort.

   ```sh
   apps/trail/scripts/test.sh -only-testing:ZeroGridTrailTests/WakePreviewTests
   apps/trail/scripts/test.sh -only-testing:ZeroGridTrailTests/WakeControllerTests
   apps/trail/scripts/test.sh -only-testing:ZeroGridTrailTests/WakeNoticesTests
   apps/trail/scripts/test.sh -only-testing:ZeroGridTrailTests/WakeTidyTests
   apps/trail/scripts/test.sh -only-testing:ZeroGridTrailTests/OpenPagesTests
   apps/trail/scripts/test.sh -only-testing:ZeroGridTrailTests/AttachmentRulesTests
   apps/trail/scripts/test.sh -only-testing:ZeroGridTrailTests/AttachmentTextsTests
   apps/trail/scripts/test.sh -only-testing:ZeroGridTrailTests/MessageTextsTests
   apps/trail/scripts/test.sh -only-testing:ZeroGridTrailTests/LiveTextsTests
   apps/trail/scripts/test.sh -only-testing:ZeroGridTrailUITests/MessagesUITests
   apps/trail/scripts/test.sh -only-testing:ZeroGridTrailUITests/AttachmentsUITests
   apps/trail/scripts/test.sh -only-testing:ZeroGridTrailUITests/LiveUITests
   apps/trail/scripts/test.sh -only-testing:ZeroGridTrailUITests/SettingsUITests
   apps/trail/scripts/test.sh
   ```

   Der letzte Befehl fährt alles; die übrigen Tests sollen grün bleiben. Die UI-Tests nutzen Server
   ohne `[apple]` oder gar keinen: Dort fragt Trail nie nach der Erlaubnis, und auf der Seite „Konto“
   fehlt der Schalter. Wackelt ein Test der Aufzeichnung (`MapModeUITests.testChooseSectionOnMap`,
   `RecordingUITests.testSwitchActivityInBar`, beide schon früher), ihn einzeln wiederholen.

6. **`kim` im Simulator anmelden,** erst nach den Tests. `test.sh` hat die App zurückgesetzt, `kim`
   braucht also einen **neuen Einladungscode**: auf **`<server>`** mit dem Befehl unter
   „Vorbereitung“ (`… user invite kim`) holen. Dann Trail aus Xcode im Simulator starten (Schema
   „ZeroGridTrail“, Ziel „iPhone 17“, ▶), **Einstellungen → Verbindungen → Server → „Adresse
   eingeben“** mit `<adresse>`, danach **Konto** → „Einladungscode eingeben“ mit dem neuen Code.
   **Noch nicht „Nachrichten“ öffnen**: Das ist Schritt 1 der Prüfliste.
7. **Auf das iPhone,** als Update über die vorhandene App (nicht vorher löschen): in Xcode das
   iPhone als Ziel, ▶.

### Worauf der erste Build am ehesten stößt

In Klammern steht, was zu versuchen ist.

- **`Wake/AppDelegate.swift`:** `@MainActor final class AppDelegate` mit
  `@UIApplicationDelegateAdaptor`; die Methoden `application(_:didRegisterForRemoteNotificationsWithDeviceToken:)`
  und `application(_:didFailToRegisterForRemoteNotificationsWithError:)` müssen genau so heißen,
  sonst kommt nie ein Kennzeichen an (kein Fehler beim Bauen, aber kein Schalter-Effekt). Die
  Methoden für die Mitteilungen sind `nonisolated` und springen mit `DispatchQueue.main.async` und
  `MainActor.assumeIsolated` auf den Hauptthread. (Meldet der Übersetzer, `assumeIsolated` gebe es
  erst ab iOS 17, mit `Task { @MainActor in … }` ersetzen und notieren.)
- **`ZeroGridTrailWake/NotificationService.swift`:** die Erweiterung; sie benutzt nur Foundation,
  UserNotifications und Security und die Dateien in `apps/trail/Shared`.
- **`ZeroGridTrailApp.swift`:** `[weak wake]` auf einem optionalen `let`, der Umgebungsschlüssel
  `\.wake` und `\.openPages` mit einer `@MainActor`-Klasse.
- **`Wake/OpenPages.swift`:** `.openPage(…)` hängt an jedem Blatt; am ehesten klemmt es an
  `ShareSheet` (eine UIKit-Ansicht) und an der Kamera. **`ChatPage.swift`:** `didSet` an einer
  `@State`-Eigenschaft und `@State` mit der Klasse `TapHold` (aus `OpenPages.swift`); deren `deinit`
  greift auf ihre Eigenschaften zu. (Meldet der Übersetzer dort einen Fehler zur Isolation, die
  beiden Eigenschaften `nonisolated(unsafe)` machen und notieren.) **`Live/LiveViews.swift`:**
  `.openPage(.input)` und `.environment(\.openPages, …)` an der Wurzel von „Live-Standort senden“,
  das über UIKit erscheint.
- **Swift 6:** Warnungen über `Sendable` bei Rückrufen sind möglich (Trail baut im Modus Swift 5);
  Fehler werden keine erwartet. Warnungen bitte nur notieren.
- **Große Körper** (`MapScreen`, `ChatPage`) können „unable to type-check this expression in
  reasonable time“ auslösen. (Teile in eigene Ansichten ziehen.)

## Bekannt und hingenommen

Das brauchst du nicht zu melden, außer es stört mehr als beschrieben:

1. War das iPhone lange aus oder ohne Netz, stellt Apple womöglich nur die letzte Mitteilung zu.
   Beim Öffnen sind alle Nachrichten da.
2. Im Gespräch steht die Nachricht erst, wenn Trail geöffnet ist und den Server erreicht. Die
   Mitteilung kommt vorher.
3. Eine Mitteilung kann einige Sekunden zu früh verschwinden, wenn du Trail genau dann öffnest, als
   sie kam.
4. „Neue Nachricht“ und gelesene Mitteilungen räumt Trail nur auf, solange es vorn ist; bei
   geschlossenem Trail bleiben sie stehen.
5. Ist der Server beim Start von Trail nicht erreichbar, fehlt der Schalter unter „Konto“, bis Trail
   wieder vorn ist und den Server erreicht.
6. Konnte Trail sich nicht anmelden, versucht es das bei jeder Rückkehr nach vorn neu.
7. Ist eine Rückfrage oder das Teilen-Blatt von iOS offen, wartet ein Antippen, bis sie weg ist.
   Nichts schließt sich darunter. Steht das Teilen-Blatt über dem Blatt der Karte, kommt bei Trail
   vorn kein Banner.
8. Antippst du eine Mitteilung, nachdem du dich abgemeldet hast, öffnet sich nichts.
9. War Apple nicht erreichbar, kann eine Mitteilung bis zu etwa 5 Minuten zu spät kommen. Danach
   gibt der Server auf; die Nachricht selbst ist trotzdem da.
10. Gibt der Server einen Weckruf nach dem letzten Versuch auf, steht `a wake-up was given up after
    4 tries: <Grund>` im Protokoll, höchstens einmal je Stunde. `<Grund>` ist `no connection`
    (Netz, Namensauflösung), `timeout` oder Status und Grund von Apple (etwa `503
    ServiceUnavailable`). Lehnt Apple ab, steht dort `Apple refused a wake-up: …`, ebenfalls
    höchstens einmal je Stunde, mit einer eigenen Uhr. Kennt Apple ein iPhone nicht mehr, steht dort
    jedes Mal `Apple no longer knows a device: …; its registration is forgotten`. Das Kennzeichen des
    iPhones steht in keiner dieser Zeilen. Kommt gar keine Mitteilung, auch kein „Neue Nachricht“,
    zuerst `sudo journalctl -u zerogrid-server -n 50 --no-pager` ansehen und die Schlüsselprobe
    (Schritt 4 oben) wiederholen.
11. Meldest du dich ohne Netz ab und dann an einem **anderen** Server an, kann der alte Server noch
    „Neue Nachricht“ auslösen, bis er vom Abmelden erfährt. Mit nur einem Server tritt das nicht auf.
12. Holt die Erweiterung gerade Name und Text, während du dich abmeldest, kann diese eine
    Mitteilung noch bis zu 15 Sekunden danach erscheinen. Danach kommt nichts mehr.
13. Kommen über 1000 Weckrufe auf einmal zusammen, entfallen weitere; die Nachrichten nie.
14. Nicht vorgesehen: Zahl am App-Symbol, Bilder in der Mitteilung, Antworten aus der Mitteilung,
    Stummschalten einzelner Gespräche, Weckruf für Base, Sky und Android. Ein Freund, der Trail mit
    eigenem Entwicklerkonto baut, bekommt keinen Weckruf (siehe README).

## (d) Prüfliste am Gerät

Aufbau: **iPhone** mit Trail und `alex`, **Simulator** mit Trail und `kim`, **Base** mit `alex`. Wenn
nicht anders gesagt, schreibt `kim` im Simulator an `alex`, und auf dem iPhone wird geschaut. Nach
jedem Schritt das Ergebnis eintragen (bestanden / nicht bestanden / nicht geprüft und was zu sehen
war), in `docs/superpowers/plans/2026-12-15-ergebnis-weckruf.md` (Muster:
`2026-12-14-ergebnis-live-standort.md`). Bei einer Mitteilung bitte immer notieren, was oben und was
darunter stand, und nach wie vielen Sekunden sie kam.

„Gesperrt“ heißt: Seitentaste drücken, Bildschirm aus. „Weggewischt“ heißt: vom unteren Rand nach
oben wischen, Trail im App-Umschalter nach oben wegschieben.

### Einschalten

1. **Frage beim ersten Öffnen (Simulator).** Trail ist nach `test.sh` frisch, `kim` angemeldet. Beim
   Start fragt Trail nicht nach Mitteilungen. Erst beim ersten Tipp auf den runden Knopf der
   Nachrichten fragt iOS, ob ZeroGrid Trail Mitteilungen senden darf, genau einmal. „Erlauben“.
   **Einstellungen → Konto** zeigt danach den Schalter „Mitteilungen bei neuen Nachrichten“ an, mit dem
   Satz „Apple erfährt nur, dass und wann eine Nachricht kam.“
   - Ergebnis:
2. **Erstes Öffnen auf dem iPhone.** Nach dem Update „Nachrichten“ öffnen. Hatte Trail die Erlaubnis
   schon (von der Navigation), fragt es nicht. Sonst fragt iOS jetzt einmal: „Erlauben“. Danach zeigt
   **Einstellungen → Konto** den Schalter an. Notieren, ob gefragt wurde.
   - Ergebnis:
3. **Schalter einschalten, ohne dass iOS je gefragt wurde (Simulator).** Trail im Simulator löschen
   (lange auf das Symbol → „App entfernen“), aus Xcode neu starten, `kim` mit einem neuen Code
   anmelden (Befehl unter „Vorbereitung“). **Nicht** „Nachrichten“ öffnen, sondern
   **Einstellungen → Konto**: Der Schalter steht an. Ausschalten, wieder einschalten: Jetzt fragt
   iOS. „Erlauben“. Der Schalter bleibt an.
   - Ergebnis:

### Ankommen

4. **Mobilfunk, gesperrt.** iPhone im WLAN aus (Kontrollzentrum), Trail im Hintergrund, gesperrt.
   WireGuard wie immer „Bei Bedarf“, den Tunnel nicht von Hand einschalten. `kim` schreibt „Test 4“.
   Binnen weniger Sekunden: Mitteilung mit „Kim“ oben und „Test 4“ darunter, mit Ton.
   Zwei- bis dreimal wiederholen.
   - Ergebnis:
5. **App weggewischt.** Wie 4, aber Trail vorher weggewischt. Mitteilung mit Name und Text.
   - Ergebnis:
6. **Heim-WLAN.** WLAN wieder an, im Heim-WLAN (Tunnel aus, wie gewohnt), gesperrt. `kim` schreibt:
   Mitteilung mit Name und Text. Steht nur „Neue Nachricht“, bitte melden (dann fehlt der Erweiterung
   vielleicht der Zugriff aufs lokale Netzwerk).
   - Ergebnis:
7. **Tunnel aus.** Mobilfunk, in der WireGuard-App den Tunnel von Hand ausschalten, gesperrt. `kim`
   schreibt: Nach höchstens 15 Sekunden kommt „ZeroGrid“ mit „Neue Nachricht“. Antippen öffnet
   Trail mit der Liste der Gespräche. Danach den Tunnel wieder einschalten und prüfen, dass
   „Bei Bedarf“ wieder an ist.
   - Ergebnis:
8. **Nach einem Neustart, vor dem ersten Entsperren.** iPhone ausschalten und wieder einschalten,
   **nicht** entsperren. `kim` schreibt: Es kommt „ZeroGrid“ mit „Neue Nachricht“ (die Erweiterung
   kann vor dem ersten Entsperren nichts lesen), oder gar nichts. Notieren, was. Entsperren, Trail
   öffnen: Die Nachricht ist da, „Neue Nachricht“ verschwindet.
   - Ergebnis:
9. **Anhänge ohne Text.** `kim` sendet ein Bild ohne Text: Mitteilung „Kim“ mit **„📷 Bild“**. Dann
   einen Punkt von der Karte, eine Route und eine Tour, je ohne Text: „📍 Kartenpunkt“, „Route“,
   „Tour“. Ein Bild **mit** Text zeigt den Text. Nirgends steht der Name einer Tour oder eines Orts.
   - Ergebnis:
10. **Live-Standort.** `kim` sendet den Live-Standort an `alex`: Mitteilung „Kim“ mit „📍 Live-Standort“.
    `kim` beendet ihn vor der Zeit: „Kim“ mit „Live-Standort beendet“. Läuft die Zeit von selbst ab,
    kommt keine Mitteilung.
    - Ergebnis:

### Antippen

11. **Trail offen im Hintergrund.** Trail mit der Karte vorn, dann zum Home-Bildschirm. `kim` schreibt,
    Mitteilung antippen: Trail kommt nach vorn, das Gespräch mit Kim ist offen, die Nachricht steht
    darin (eventuell erst nach ein, zwei Sekunden).
    - Ergebnis:
12. **Trail ruhend.** Wie 11, aber Trail mindestens 10 Minuten im Hintergrund lassen und das iPhone
    gesperrt. Mitteilung antippen und entsperren: das Gespräch mit Kim.
    - Ergebnis:
13. **Trail geschlossen.** Trail weggewischt, iPhone gesperrt. `kim` schreibt. Die Mitteilung **auf
    dem gesperrten Bildschirm** antippen und entsperren (Face ID oder Code): Trail startet und öffnet
    das Gespräch mit Kim, kurz nachdem die Karte da ist. Noch einmal, aber **direkt nach dem
    Wegwischen** und ohne Sperren: `kim` schreibt, sobald Trail weg ist, und du tippst die Mitteilung
    sofort an. Wieder das Gespräch. Zum Schluss eine „Neue Nachricht“ wie in Schritt 7 (Tunnel aus),
    Trail weggewischt, iPhone gesperrt: auf dem gesperrten Bildschirm antippen und entsperren. Trail
    startet mit der Liste der Gespräche. Danach den Tunnel wieder einschalten.
    - Ergebnis:
14. **Statistik, Packliste, Ausrüstung offen.** Trail vorn, im Reiter „Touren“ oben „Statistik“ offen. `kim`
    schreibt: Oben kommt ein Banner, **ohne Ton**. Antippen: Die Statistik schließt sich von selbst,
    das Gespräch mit Kim öffnet sich. Dasselbe im Reiter „Packen“ mit einer offenen Packliste und mit
    „Ausrüstung“. Ist dort aber ein Formular offen (Gegenstand bearbeiten oder hinzufügen), bleibt es
    offen, und das Gespräch kommt erst, wenn du es schließt.
    - Ergebnis:
15. **Kamera in einem anderen Gespräch.** Auf dem iPhone das Gespräch mit Lea öffnen, „+“ →
    „Kamera“. `kim` schreibt: Banner ohne Ton. Antippen: **Die Kamera bleibt offen.** Ein Bild
    aufnehmen: Die Seite mit dem Bild vor dem Senden erscheint, **das Bild ist da** und das Gespräch
    mit Kim kommt noch nicht. Das Bild an Lea senden: Erst jetzt öffnet sich das Gespräch mit Kim.
    Bei Lea (zweite Base am Linux-Rechner, wie in Meilenstein 4) ist das Bild angekommen. Noch einmal
    mit einem Entwurf im Feld von Lea: Nach dem Wechsel zu Kim und zurück steht der Entwurf noch da.
    - Ergebnis:
16. **Kamera über der Karte.** Ohne Aufzeichnung den Kamera-Knopf über der Karte. `kim` schreibt,
    Banner antippen: Die Kamera bleibt. Kamera schließen: Das Gespräch mit Kim öffnet sich.
    - Ergebnis:
17. **Laufende Sprachnotiz.** Eine Aufzeichnung starten, „Sprachnotiz“ tippen und sprechen. `kim`
    schreibt, Banner antippen: Die Aufnahme läuft weiter, nichts schließt sich. „Stopp“: Ist danach
    noch eine Seite mit Eingabe offen, erst wenn du sie schließt, sonst gleich, öffnet sich das
    Gespräch. Die Sprachnotiz ist in der Tour. Danach die Aufzeichnung beenden.
    - Ergebnis:
18. **Rückfrage zum Löschen offen.** Im Gespräch mit Lea lange auf eine Nachricht drücken →
    „Bei mir löschen“, die Rückfrage steht. `kim` schreibt, Banner antippen: Die Rückfrage bleibt,
    nichts anderes passiert. „Abbrechen“: Jetzt öffnet sich das Gespräch mit Kim. Die Nachricht bei
    Lea ist noch da.
    - Ergebnis:

### Trail vorn

19. **Karte vorn.** Trail vorn mit der Karte (Blatt unten oder halb). `kim` schreibt: **keine**
    Mitteilung von iOS, aber wie bisher der Hinweis „Kim: …“ unter der Suche. Dasselbe mit ganz
    hochgezogenem Blatt: der Hinweis oben im Blatt.
    - Ergebnis:
20. **Gespräch vorn.** Das Gespräch mit Kim ist offen: keine Mitteilung, die Nachricht erscheint im
    Gespräch.
    - Ergebnis:
21. **Andere Seiten vorn.** Nacheinander offen: die Statistik, das Gespräch mit Lea, die Liste der
    Gespräche. Jedes Mal kommt ein Banner ohne Ton. Im Blatt (etwa **Einstellungen → Konto**) gilt
    dagegen dasselbe wie auf der Karte: kein Banner, sondern der Hinweis.
    - Ergebnis:

### Aufräumen

22. **In Base gelesen.** Trail weggewischt, iPhone gesperrt. `kim` schreibt zwei Nachrichten: zwei
    Mitteilungen. In Base (`alex`) das Gespräch mit Kim öffnen. Die Mitteilungen bleiben, solange
    Trail zu ist. Trail öffnen (Karte vorn), ein paar Sekunden warten, dann von oben die
    Mitteilungszentrale herunterziehen: Die beiden Mitteilungen sind weg.
    - Ergebnis:
23. **„Neue Nachricht“ verschwindet.** Wie Schritt 7 eine „Neue Nachricht“ erzeugen, Tunnel wieder an,
    dann Trail öffnen: Die Mitteilung ist weg.
    - Ergebnis:

### Schalter und Konto

24. **Schalter aus und an.** **Einstellungen → Konto**, Schalter aus. Trail weggewischt, gesperrt,
    `kim` schreibt: **keine** Mitteilung. Schalter wieder an, Trail weggewischt, gesperrt, `kim`
    schreibt: Mitteilung mit Name und Text.
    - Ergebnis:
25. **Abgelehnt in den iOS-Einstellungen.** **Einstellungen von iOS → Apps → ZeroGrid Trail →
    Mitteilungen** ausschalten. Zurück in Trail, **Einstellungen → Konto**: statt des Schalters „In den
    iPhone-Einstellungen ausgeschaltet“ und „Einstellungen öffnen“. Der Knopf führt zu den
    Mitteilungen von Trail. Wieder einschalten, zurück in Trail: Der Schalter ist wieder da, und eine
    Nachricht von `kim` kommt wieder als Mitteilung (Trail weggewischt).
    - Ergebnis:
26. **Abmelden ohne Netz, danach schreiben (nur Simulator, `kim`).** Am **Mac** WLAN und Netzkabel
    aus, sodass der Simulator kein Netz hat. Im Simulator **Einstellungen → Konto** → „Abmelden“ und
    bestätigen. Mac wieder ans Netz (mit VPN, falls du nicht zu Hause bist). Im Simulator
    zum Home-Bildschirm (Menü Device → Home). Auf dem iPhone an Kim schreiben: Im Simulator erscheint
    **keine** Mitteilung, auch kein „Neue Nachricht“, auch nicht nach einer Minute. Dann `kim` mit
    neuem Code wieder anmelden (Befehl unter „Vorbereitung“): Ohne neue Frage kommen wieder
    Mitteilungen.
    - Ergebnis:
27. **Gesperrtes Konto (das Testkonto `kim`, nie dein eigenes).** Gesperrt wird `kim`; der Simulator
    mit `kim` ist hier der Empfänger, das iPhone (`alex`) schreibt. Dein Konto `alex` bleibt
    unberührt. Trail im Simulator zum Home-Bildschirm (Menü Device → Home). Auf **`<server>`**:

    ```sh
    sudo -u zerogrid /usr/local/bin/zerogrid-server --config /etc/zerogrid/server.toml user disable kim
    ```

    Auf dem iPhone an Kim schreiben: Dort „Nicht gesendet – Empfänger nicht erreichbar“, im Simulator
    keine Mitteilung. Entsperren:

    ```sh
    sudo -u zerogrid /usr/local/bin/zerogrid-server --config /etc/zerogrid/server.toml user enable kim
    ```

    Auf dem iPhone „Erneut versuchen“: Im Simulator kommt die Mitteilung. Im Simulator danach Trail
    öffnen und **Einstellungen → Konto** → „Jetzt abgleichen“ (nach „gesperrt“ wartet der Abgleich,
    bis man ihn anstößt).

    **Kommen im Simulator gar keine Mitteilungen** (siehe „Vorbereitung“), ist hier nur geprüft, dass
    das iPhone „Nicht gesendet“ zeigt und nach dem Entsperren senden kann. Dass ein gesperrtes Konto
    keine Mitteilung bekommt, ist dann am Gerät **nicht geprüft**; am Server prüft es der Linux-Test
    `disabled_and_removed_devices_are_not_woken`. Bitte so ins Ergebnis schreiben. Das eigene Konto
    `alex` dafür nicht sperren.
    - Ergebnis:

### Neben anderem

28. **Führung wie bisher.** Eine Route führen, Trail in den Hintergrund, gesperrt, und von der Route
    abweichen (oder im Simulator mit `xcrun simctl location` eine Route abfahren lassen, die
    abweicht). Die Mitteilung der Führung kommt wie bisher. Mit Trail vorn kommt sie wie bisher nicht.
    Antippen einer Mitteilung der Führung öffnet Trail, ohne ein Gespräch zu öffnen.
    - Ergebnis:
29. **Senden bleibt schnell, wenn der Server Apple nicht erreicht.** Auf **`<server>`** den Weg nach
    außen über Port 443 für 10 Minuten sperren (er geht danach von selbst wieder auf):

    ```sh
    sudo systemctl stop zgprobe-end.timer 2>/dev/null; sudo systemctl reset-failed zgprobe-end.service zgprobe-end.timer 2>/dev/null; true
    sudo nft add table inet zgprobe
    sudo nft add chain inet zgprobe out '{ type filter hook output priority 0; }'
    sudo nft add rule inet zgprobe out tcp dport 443 drop
    sudo systemd-run --unit=zgprobe-end --on-active=10min /usr/sbin/nft delete table inet zgprobe
    ```

    Die erste Zeile räumt Reste eines früheren Durchgangs dieses Schritts weg, sonst lehnt
    `systemd-run` den Namen `zgprobe-end` ab. Sie gibt keine Ausgabe; auch beim ersten Mal ist das
    richtig.

    iPhone im Heim-WLAN, das Gespräch mit Kim offen. `kim` schreibt dreimal hintereinander: Im
    Simulator ist „Wartet auf den Server“ jedes Mal nach etwa einer Sekunde weg, auf dem iPhone steht
    die Nachricht so schnell wie sonst. Dann Trail auf dem iPhone weggewischt, `kim` schreibt: keine
    Mitteilung. Den Weg wieder öffnen:

    ```sh
    sudo nft delete table inet zgprobe
    sudo systemctl stop zgprobe-end.timer
    ```

    Meldet eine der beiden Zeilen, dass es die Tabelle oder den Timer nicht gibt, waren die 10 Minuten
    schon um; das ist in Ordnung. Kommt die Mitteilung danach noch (bis zu etwa 5 Minuten später), ist
    das richtig (siehe „Bekannt“, 9). Eine weitere Nachricht von `kim` kommt wieder sofort als
    Mitteilung.

    Willst du auch die Zeile im Protokoll sehen: den Weg erst **7 Minuten** nach der Nachricht an das
    weggewischte Trail wieder öffnen (vor den 10 Minuten des Timers). Vorher auf **`<server>`**:

    ```sh
    sudo journalctl -u zerogrid-server --since -10min --no-pager | grep "given up"
    ```

    Dort steht dann `a wake-up was given up after 4 tries: timeout` (oder `no connection`), ohne
    Kennzeichen. Die späte Mitteilung kommt in diesem Fall nicht mehr.
    - Ergebnis:

### Antippen über zwei besondere Seiten

30. **„Live-Standort senden“ aus der Leiste offen.** Auf dem iPhone den Live-Standort an Lea senden
    (15 Minuten), Trail mit der Karte vorn, Blatt unten. Auf die Leiste „Du sendest deinen Standort
    an Lea“ tippen: „Live-Standort senden“ öffnet sich. `kim` schreibt: Banner ohne Ton. Antippen:
    Die Seite bleibt offen, nichts schließt sich, und es öffnet sich nichts. „Abbrechen“: Jetzt
    öffnet sich das Gespräch mit Kim. Noch einmal mit der **Statistik** offen (Reiter „Touren“, oben
    „Statistik“), dort auf die Leiste tippen, `kim` schreibt, Banner antippen: Beide Seiten bleiben
    offen. Nach „Abbrechen“ schließt sich die Statistik von selbst, und das Gespräch mit Kim öffnet
    sich. Danach den Live-Standort mit „Beenden“ beenden.
    - Ergebnis:
31. **GPX teilen offen.** Im Reiter „Touren“ eine aufgezeichnete Tour öffnen, „Als GPX teilen“: Das
    Teilen-Blatt von iOS steht. Zum Home-Bildschirm wechseln (Trail bleibt im Hintergrund, das Blatt
    offen). `kim` schreibt, Mitteilung antippen: Trail kommt nach vorn, **das Teilen-Blatt bleibt**,
    nichts anderes passiert. Das Blatt schließen (nach unten wischen): Jetzt öffnet sich das Gespräch
    mit Kim. (Solange Trail mit dem Blatt vorn ist, kommt kein Banner: Trail hält den Hinweis dann für
    sichtbar.)
    - Ergebnis:

**Zum Schluss:** Unter **Einstellungen von iOS → Mitteilungen → Vorschauen zeigen** den alten Wert
wieder einstellen.

## Was bei einem Fehler zurückmelden

- **Beim Bauen:** die Meldung des Übersetzers mit Datei und Zeile, und was du geändert hast, damit es
  baut (oder dass du nicht weiterkamst). Bei der Signatur den Wortlaut aus „Signing & Capabilities“.
- **Bei einem Test:** den Namen des Tests, die Zeile der gescheiterten Prüfung und ihre Meldung; bei
  UI-Tests, wenn möglich, das Bild aus dem Testbericht von Xcode.
- **Am Gerät:** den Schritt der Prüfliste, welches Gerät, was oben und unten in der Mitteilung stand
  und was erwartet war, mit Uhrzeit. Dazu: WLAN oder Mobilfunk, VPN an oder aus, Trail vorn, im
  Hintergrund, weggewischt oder gesperrt. **Kein Geräte-Kennzeichen**, keine Orte.
- **Am Server:** `sudo journalctl -u zerogrid-server -n 50 --no-pager`. Das Protokoll enthält weder
  Schlüssel noch Kennzeichen. Vor dem Weitergeben den Namen des Rechners entfernen, den `journalctl`
  in jede Zeile schreibt.

## Danach

Funde und Korrekturen in `docs/superpowers/plans/2026-12-15-ergebnis-weckruf.md` schreiben,
committen und pushen. Gemerged wird auf dem Linux-Rechner, nachdem die Prüfliste durch ist.
