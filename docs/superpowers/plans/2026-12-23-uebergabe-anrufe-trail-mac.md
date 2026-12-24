# Übergabe Anrufe, Meilenstein 2 (Trail bei offener App), an Mac und iPhone

Stand: 2026-12-23 · Branch `feature/anrufe-trail` (von `main` ab `84998f56`) · Plan
`docs/superpowers/plans/2026-12-23-anrufe-meilenstein-2-trail.md` · Entwurf
`docs/superpowers/specs/2026-12-21-anrufe-design.md` · Mockup `design/mockups/trail-calls.html`

Danach kann man in Trail aus einer Unterhaltung anrufen und angerufen werden, solange Trail offen ist.
Meilenstein 2 ist fertig, wenn Trail auf dem Mac gebaut ist, die Tests laufen und die Prüfliste durch
ist. Gemerged wird erst danach.

**Der neue Swift-Code wurde unter Linux geschrieben und nie für iOS gebaut.** Niemand hat die neue Seite
gesehen, und kein Ton ist je durch Trail gelaufen. Übersetzungsfehler sind möglich: beheben und jede
Korrektur notieren (Datei, Zeile, was geändert wurde).

## Platzhalter

Das Repository ist öffentlich. Hier stehen deshalb keine echten Adressen und Namen, und auch im Ergebnis
und auf Bildschirmfotos bitte keine. Ersetze, was in spitzen Klammern steht, **samt den Klammern**.

| Platzhalter | Was du einsetzt |
|---|---|
| `<adresse>` | Adresse des Servers mit Port, wie in Trail unter „Verbindungen → Server“ (z. B. `192.0.2.45:8770`) |
| `<server>` | der Name, unter dem du den Server vom Linux-Rechner mit `ssh <server>` erreichst |
| `<iphone>` | die Kennung deines iPhones (Schritt 6 zeigt sie) |
| `<gerät>` | der Simulator: `"iPhone 17"`, mit den Anführungszeichen |

`alex` steht für dein eigenes Konto (iPhone), `kim` für das Testkonto (Simulator), `lea` für ein drittes
Konto, das nur drei Prüfungen brauchen.

## Vorbereitung

- **Der Branch ist noch nicht auf GitHub.** Ohne Schritt 1 findet ihn der Mac nicht.
- **Am Server ist nichts zu tun.** Er kann Anrufe seit Meilenstein 1. Schritt 2 sieht nur nach.
- **Base und Sky** müssen nicht neu gebaut werden. Es gibt kein neues Datenbank-Schema.
- **Die Korrekturen nach der Schlussprüfung sind drin** (Code `f231697f`). Hol dir unmittelbar vor dem
  Bauen den neuesten Stand (Schritt 3), und schreib den Commit ins Ergebnis.
- **Die Geräte:** iPhone mit `alex`, Simulator auf dem Mac mit `kim`. **Kein Testkonto auf dem iPhone.**
- **Kopfhörer am Mac** ersparen dir ein Pfeifen, wenn Mac und iPhone im selben Raum stehen.

## Schritte

**Schritt 1, auf dem Linux-Rechner.** Den Branch hochladen, wenn du damit einverstanden bist:

```sh
cd ~/Coding/zerogrid
git push -u origin feature/anrufe-trail
```

Gut ist: Am Ende steht `feature/anrufe-trail -> feature/anrufe-trail`.

**Schritt 2, auf dem Mac.** Kann der Server Anrufe?

```sh
curl http://<adresse>/api/v1/status
```

Gut ist: In der Antwort steht `"calls":true`. Steht dort `"calls":false` oder fehlt `calls`, hier
anhalten: Dann zeigt Trail keinen Telefon-Knopf. Die Lösung steht in
`docs/superpowers/plans/2026-12-22-uebergabe-anrufe-server.md`, Abschnitt (c).

**Schritt 3, auf dem Mac,** im Ordner des Repositorys. Alle weiteren Mac-Befehle laufen auch dort:

```sh
git fetch
git checkout feature/anrufe-trail
git pull
git log -1 --oneline
```

Gut ist: Die letzte Zeile zeigt den neuesten Commit. Den notieren.

**Schritt 4, auf dem Mac.** Kern bauen, dann das Projekt erzeugen. Die Schnittstelle des Kerns hat sich
geändert, deshalb geht es nicht ohne den ersten Befehl:

```sh
apps/trail/scripts/build-core.sh
grep -c "case call(" apps/trail/Generated/outdoor_core.swift
(cd apps/trail && xcodegen generate)
```

Gut ist: Der zweite Befehl zeigt eine Zahl größer als 0. `xcodegen` darf an `Info.plist` nichts mehr
ändern (`git status` zeigt keine geänderte Datei).

**Schritt 5, auf dem Mac.** Bauen und testen, in dieser Reihenfolge. Der erste Befehl baut die ganze App
und lädt das neue Paket WebRTC von GitHub; Übersetzungsfehler kommen also dort:

```sh
apps/trail/scripts/test.sh -only-testing:ZeroGridTrailTests/CallSoundTests
apps/trail/scripts/test.sh -only-testing:ZeroGridTrailTests/CallControllerTests
apps/trail/scripts/test.sh -only-testing:ZeroGridTrailTests/CallTimesTests -only-testing:ZeroGridTrailTests/CallNetworkTests -only-testing:ZeroGridTrailTests/CallTextsTests -only-testing:ZeroGridTrailTests/CallFakesTests
apps/trail/scripts/test.sh -only-testing:ZeroGridTrailTests/AudioUseTests -only-testing:ZeroGridTrailTests/AppCallSystemTests -only-testing:ZeroGridTrailTests/RingbackTests
apps/trail/scripts/test.sh -only-testing:ZeroGridTrailTests/TurnAnnouncerTests -only-testing:ZeroGridTrailTests/GuideControllerTests -only-testing:ZeroGridTrailTests/MediaControllerTests
apps/trail/scripts/test.sh -only-testing:ZeroGridTrailTests
apps/trail/scripts/test.sh -only-testing:ZeroGridTrailUITests/CallUITests
apps/trail/scripts/test.sh -only-testing:ZeroGridTrailUITests/MessagesUITests -only-testing:ZeroGridTrailUITests/LiveUITests
apps/trail/scripts/test.sh
```

Gut ist: Jeder Befehl endet mit `** TEST SUCCEEDED **`. Zwei ältere Tests wackeln manchmal
(`MapModeUITests.testChooseSectionOnMap`, `RecordingUITests.testSwitchActivityInBar`). Scheitert einer
davon, ihn einzeln wiederholen.

**Schritt 6, auf dem Mac,** mit dem iPhone am Kabel und entsperrt. Trail als Update installieren, die
vorhandene App **nicht** löschen:

```sh
(cd apps/trail && xcodebuild build -project ZeroGridTrail.xcodeproj -scheme ZeroGridTrail -destination 'generic/platform=iOS' -derivedDataPath build/iphone -allowProvisioningUpdates)
xcrun devicectl list devices
xcrun devicectl device install app --device <iphone> apps/trail/build/iphone/Build/Products/Debug-iphoneos/ZeroGridTrail.app
```

Gut ist: `** BUILD SUCCEEDED **`, der zweite Befehl nennt dein iPhone mit seiner Kennung, der dritte
meldet `App installed`. Auf dem **iPhone** sind Touren, Routen und Gespräche noch da.

**Schritt 7, auf dem Mac,** erst nach den Tests, denn sie setzen die App im Simulator zurück. Trail im
Simulator neu bauen, installieren und das Mikrofon erlauben:

```sh
xcrun simctl boot <gerät>
(cd apps/trail && xcodebuild build -project ZeroGridTrail.xcodeproj -scheme ZeroGridTrail -destination 'platform=iOS Simulator,name=iPhone 17' -derivedDataPath build/simulator)
xcrun simctl install <gerät> apps/trail/build/simulator/Build/Products/Debug-iphonesimulator/ZeroGridTrail.app
xcrun simctl privacy <gerät> grant microphone de.zeibig.zerogrid.trail
xcrun simctl launch <gerät> de.zeibig.zerogrid.trail
```

Gut ist: Der letzte Befehl nennt eine Zahl hinter `de.zeibig.zerogrid.trail:`. Meldet der erste, dass der
Simulator schon läuft (`current state: Booted`), ist das in Ordnung.

Das Erlauben des Mikrofons kann Trail beenden. Deshalb steht es **vor** dem Start. Den Ton nimmt der
Simulator vom Mikrofon des Macs. Fragt macOS danach, erlauben.

**Schritt 8, im Simulator.** `kim` anmelden, falls nicht mehr angemeldet: **Einstellungen → Verbindungen →
Server** mit `<adresse>`, dann **Konto**. Ohne Fenster macht das die Claude-Sitzung auf dem Mac mit einem
Wegwerf-UI-Test, wie bei den Nachrichten; er gehört nicht in den Branch.

Einen neuen Einladungscode gibt es, falls nötig, auf dem Server. Dorthin kommst du **vom Linux-Rechner** aus:

```sh
ssh <server>
```

Ab jetzt gelten die Befehle in diesem Fenster **auf dem Server**, bis du dort `exit` eingibst. So geht es auch
bei jedem späteren Block „auf dem Server“.

```sh
sudo -u zerogrid /usr/local/bin/zerogrid-server --config /etc/zerogrid/server.toml user invite kim
```

**Schritt 9, auf dem iPhone.** „Nachrichten“ öffnen, `kim` antippen, eine Nachricht schreiben. Sie macht das
Gespräch mit dir bei `kim` zum obersten; das braucht die Fernbedienung unten.

Gut ist: Neben „⋯“ steht ein Telefon. Fehlt es, das Gespräch schließen und wieder öffnen; der Server muss
dabei erreichbar sein.

**Schritt 10.** Die [Prüfliste](#prüfliste) durchgehen.

## Den Simulator ohne Fenster bedienen

**Auf dem Mac.** Trail muss im Simulator laufen und vorn sein. Der Name am Ende sagt, was geschieht:

```sh
xcrun simctl spawn <gerät> notifyutil -p de.zeibig.zerogrid.trail.call.start
xcrun simctl spawn <gerät> notifyutil -p de.zeibig.zerogrid.trail.call.answer
xcrun simctl spawn <gerät> notifyutil -p de.zeibig.zerogrid.trail.call.decline
xcrun simctl spawn <gerät> notifyutil -p de.zeibig.zerogrid.trail.call.hangup
xcrun simctl spawn <gerät> notifyutil -p de.zeibig.zerogrid.trail.call.mute
```

| Ende des Namens | Wirkung |
|---|---|
| `start` | ruft den Kontakt des **obersten Gesprächs** in „Nachrichten“ an |
| `answer` | nimmt den Anruf an, der klingelt |
| `decline` | lehnt ihn ab |
| `hangup` | legt auf |
| `mute` | schaltet Stumm ein, beim nächsten Mal wieder aus |

Die Befehle melden nichts zurück. Was im Simulator zu sehen ist, zeigt ein Bildschirmfoto:

```sh
xcrun simctl io <gerät> screenshot ~/Desktop/simulator.png
```

Die Fernbedienung gibt es nur im Debug-Build für den Simulator, nicht in der App auf dem iPhone. Im
Simulator gibt es kein CallKit: Dort zeigt Trail einen Anruf auf seiner eigenen Seite mit „Annehmen“ und
„Ablehnen“.

## Das Log lesen

Trail schreibt Zeiten und Qualität in das Systemlog des iPhones, ohne Namen und ohne Kennung des Anrufs.
Notiere dir deshalb die Uhrzeit jedes Versuchs. Hole das Log gleich nach den Versuchen, denn iOS hebt es
nicht lange auf.

**Auf dem Mac,** mit dem iPhone am Kabel und entsperrt. Der erste Befehl fragt nach dem Passwort des Macs.
Er schreibt in einen neuen Ordner; gibt es `anruf1` schon, nimm `anruf2` (in beiden Befehlen):

```sh
sudo /usr/bin/log collect --device --last 1h --output ~/Desktop/anruf1.logarchive
/usr/bin/log show ~/Desktop/anruf1.logarchive --style compact --predicate 'subsystem == "de.zeibig.zerogrid.trail" AND category == "call"'
```

Bitte `/usr/bin/log` ausschreiben: `log` allein meint im Terminal des Macs einen anderen Befehl. Sind
mehrere Geräte verbunden, statt `--device` das hier nehmen: `--device-name "<name>"`, mit dem Namen deines
iPhones aus der Liste in Schritt 6 (die Kennung `<iphone>` von dort gilt hier nicht). Das Archiv enthält das Log
des ganzen iPhones. Gib es nicht weiter und lösche es am Ende; ins Ergebnis kommen nur Zeilen aus dem zweiten
Befehl.

Dasselbe für den Simulator, **auf dem Mac**:

```sh
xcrun simctl spawn <gerät> log show --last 1h --style compact --predicate 'subsystem == "de.zeibig.zerogrid.trail" AND category == "call"'
```

| Zeile (Zahlen als Beispiel) | Bedeutung |
|---|---|
| `connected 640 ms after open` | Die Verbindung steht. |
| `first sound 820 ms after open` | **Zeit bis zum ersten Ton.** Auf etwa 0,2 s genau. |
| `no sound within 10 s of the connection` | Verbindung da, aber es kam kein Ton an. |
| `disconnected`, `failed` | Die Verbindung ist abgerissen. |
| `restart begins` | **Netzwechsel:** Trail sucht einen neuen Weg. |
| `connected again 3400 ms after the restart` | So lange dauerte das ab dem Suchen. |
| `connected again 3900 ms after the break` | So lange dauerte es ab dem Abriss. |
| `rtt 48 ms, jitter 4 ms, lost 0, received 512` | **Qualität,** alle 10 Sekunden: Weg hin und zurück, Schwankung, verlorene und empfangene Pakete seit Beginn. `-1` heißt unbekannt. |
| `failed: …`, `CallKit refused: …`, `audio failed: …`, `no connection could be made`, `the connection takes no sound`, `the new access was not taken` | Ein Schritt ist gescheitert. Die Zeile ins Ergebnis übernehmen. |

Drei Dinge dazu:

- „open“ ist der Moment, in dem Trail nach dem Annehmen den Zugang zum Relay hat und die Verbindung
  öffnet. Was vorher vergeht, zählt nicht mit.
- WebRTC bemerkt einen Abriss erst nach einem Moment. Die Sekunden ohne Ton deshalb auch mit der Uhr
  zählen.
- **Ein neuer Weg ohne Unterbrechung:** Bleibt der Ton beim Wechsel da, gibt es keine Zeile
  `disconnected`. Dann hängt `… after the restart` davon ab, dass WebRTC das neue Verbindungspaar meldet.
  Ob es das tut, ist nicht erprobt. Steht nach `restart begins` nichts mehr, obwohl der Ton da ist, bitte
  genau so notieren: Dann fehlt nur die Messung, nicht der Ton. Beim nächsten Abriss steht dann eine zu
  lange Zeit im Log.

## Prüfliste

Ergebnisse nach `docs/superpowers/plans/2026-12-23-ergebnis-anrufe-trail-mac.md`, mit der Nummer: „grün“,
„rot“ und was zu sehen war, oder „nicht geprüft“ und warum. Trail ist auf beiden Geräten offen und vorn,
wenn nichts anderes dasteht. „Kim ruft an“ und „Kim nimmt an“ heißt: Fernbedienung am Mac.

**Mobilfunk** heißt: am iPhone WLAN aus, VPN an. Vor Nr. 5 am iPhone in Safari
`http://<adresse>/api/v1/status` öffnen: Kommt die Antwort, steht das VPN. **Der Ton durch das VPN und die
neuen Regeln der Firewall ist noch nie gelaufen.** Bleibt es bei „Verbindet …“ und endet nach etwa 20 s mit
„Verbindung abgebrochen“, obwohl es im WLAN geht, dann **auf dem Server** nachsehen (angemeldet mit
`ssh <server>` vom Linux-Rechner, danach `exit`) und die Ausgabe notieren. Gut sind zwei Zeilen, eine davon mit
`wg0`:

```sh
sudo nft list ruleset | grep 3478
```

### Anrufen und annehmen

| Nr. | Situation | Erwartet | Ergebnis |
|---|---|---|---|
| 1 | Heim-WLAN: am iPhone im Gespräch mit Kim auf das Telefon tippen, Kim nimmt an | „Ruft an …“, „Klingelt …“ mit leisem Freizeichen, „Verbindet …“, dann läuft die Zeit. Ton in beide Richtungen, ohne Echo. | |
| 2 | Heim-WLAN: Kim ruft an, am iPhone in der Anzeige von iOS annehmen | iOS zeigt den Anruf mit Kims Namen. Danach die Seite des Gesprächs, Ton in beide Richtungen. | |
| 3 | Nr. 1 und 2 zusammen fünfmal | Zeit bis zum ersten Ton aus dem Log, unten in die Tabelle. | |
| 4 | Einen Anruf von jeder Seite auflegen | Er endet auf beiden Geräten. Beim anderen steht kurz „Beendet“. In Trail und Base steht „Anruf · … min“ mit der Uhrzeit. | |
| 5 | **Mobilfunk:** iPhone ruft Kim an | wie Nr. 1 | |
| 6 | **Mobilfunk:** Kim ruft an | wie Nr. 2 | |
| 7 | Nr. 5 und 6 zusammen fünfmal | Zeit bis zum ersten Ton aus dem Log, unten in die Tabelle. | |

Zeit bis zum ersten Ton (`first sound … ms after open`):

| Netz | 1 | 2 | 3 | 4 | 5 |
|---|---|---|---|---|---|
| Heim-WLAN | | | | | |
| Mobilfunk mit VPN | | | | | |

### Wenn kein Gespräch zustande kommt

| Nr. | Situation | Erwartet | Ergebnis |
|---|---|---|---|
| 8 | iPhone ruft an, Kim lehnt ab | „Abgelehnt“, die Seite schließt nach etwa 2 s. Zeile bei dir „Anruf · abgelehnt“, bei Kim „Anruf abgelehnt“. | |
| 9 | Kim ruft an, am iPhone ablehnen | Kim sieht „Abgelehnt“. Es klingelt nirgends weiter. | |
| 10 | iPhone ruft an, niemand nimmt an | Nach 45 s „Nicht angenommen“. Zeile bei dir „Anruf · nicht angenommen“, bei Kim „Verpasster Anruf“, ungelesen. | |
| 11 | Kim ruft an, am iPhone nichts tun | Nach 45 s hört es auf. „Verpasster Anruf“ steht ungelesen im Gespräch. | |
| 12 | iPhone ruft an und legt auf, während es bei Kim klingelt | Bei Kim hört es sofort auf. Bei Kim „Verpasster Anruf“. | |
| 13 | Kim ruft an und legt auf, während es am iPhone klingelt | Die Anzeige von iOS verschwindet sofort. „Verpasster Anruf“. | |
| 14 | iPhone ruft an und legt sofort wieder auf (unter 1 s) | Der Anruf ist weg, bei Kim klingelt es nicht weiter. | |
| 15 | Beide rufen sich im selben Moment an | **Ein** Gespräch, am iPhone **eine** Anzeige von iOS. Bitte dreimal versuchen. | |
| 16 | Kim ruft an; am iPhone im Gespräch mit Kim auf das Telefon tippen | Das nimmt den Anruf an. | |
| 17 | Besetzt, `lea` ruft an, während du mit Kim sprichst (siehe unten) | `lea` bekommt `over: busy`. Dein Gespräch läuft ungestört, am iPhone klingelt nichts. Danach kann dort „Verpasster Anruf“ von Lea stehen, ungelesen; das ist richtig. | |
| 18 | Besetzt, du rufst Kim an, während es dort wegen `lea` klingelt (siehe unten) | Am iPhone „Besetzt“. Zeile „Anruf · nicht angenommen“. | |

**Für Nr. 17, 18 und 45: das dritte Gerät.** Je Konto geht nur ein Anruf, deshalb braucht „besetzt“ ein
drittes Konto. `call-cli` ist ein Gerät ohne Ton.

**Zuerst nachsehen, ob es `lea` schon gibt,** etwa vom Test des Live-Standorts. **Auf dem Server** (angemeldet mit
`ssh <server>` vom Linux-Rechner, danach `exit`):

```sh
sudo -u zerogrid /usr/local/bin/zerogrid-server --config /etc/zerogrid/server.toml user list
```

Jede Zeile ist ein Konto und beginnt mit dem Anmeldenamen. Steht am Ende `disabled`, ist es gesperrt; `no password`
heißt, dass noch nie ein Code eingelöst wurde. Was du dann tust:

| In der Liste | Weiter |
|---|---|
| keine Zeile `lea` | (a), dann (c) |
| `lea`, am Ende `disabled` | zuerst entsperren (unten), dann wie in der passenden Zeile darunter |
| `lea`, und du weißt das Passwort | nichts einzulösen: gleich `call-cli` anmelden |
| `lea`, Passwort vergessen oder `no password` | (b), dann (c) |

Entsperren, **auf dem Server;** der Befehl zeigt nichts an, wenn es geklappt hat:

```sh
sudo -u zerogrid /usr/local/bin/zerogrid-server --config /etc/zerogrid/server.toml user enable lea
```

(a) Das Konto anlegen, **auf dem Server.** Die erste Zeile der Ausgabe ist der Einladungscode, er gilt sieben Tage:

```sh
sudo -u zerogrid /usr/local/bin/zerogrid-server --config /etc/zerogrid/server.toml user add lea --display Lea
```

(b) Einen neuen Code für das vorhandene Konto holen, **auf dem Server:**

```sh
sudo -u zerogrid /usr/local/bin/zerogrid-server --config /etc/zerogrid/server.toml user invite lea
```

(c) Den Code einlösen, **auf dem Linux-Rechner,** dein eigenes Base vorher beenden. Den Ordner `~/zerogrid-lea` kann es
von einem früheren Test schon geben. Ist Lea in dem Base dort noch angemeldet, kannst du es weiter benutzen; einen
Code löst man dort aber nicht ein. Deshalb nimmt der Block einen neuen Ordner. Gibt es auch `~/zerogrid-lea-anrufe`
schon, nimm einen anderen Namen. In dem leeren Base, das sich öffnet, unter **Einstellungen → Verbindungen →
Server** `<adresse>` eintragen, „Einladung einlösen“ wählen, den Code und ein neues Passwort eingeben, dann dieses
Base wieder beenden:

```sh
cd ~/Coding/zerogrid
OUTDOOR_DATA_DIR="$HOME/zerogrid-lea-anrufe" cargo run --release -p zerogrid-base
```

**Auf dem Linux-Rechner** `call-cli` anmelden; es fragt nach Leas Passwort:

```sh
cd ~/Coding/zerogrid
cargo run --release -p call-cli -- --data ~/call-cli/lea login <adresse> lea
```

Für Nr. 17 **auf dem Linux-Rechner**, mit deinem Anzeigenamen statt `Alex`:

```sh
cargo run --release -p call-cli -- --data ~/call-cli/lea call Alex
```

Für Nr. 18 **auf dem Linux-Rechner**; sobald dort `ringing` steht, rufst du mit dem iPhone Kim an:

```sh
cargo run --release -p call-cli -- --data ~/call-cli/lea call Kim
```

Lass Kim diesen Anruf nicht annehmen: Mit einer App kommt `call-cli` zu keinem Gespräch. Danach steht bei Kim
Lea oben in „Nachrichten“. Schreib Kim vom iPhone eine Nachricht, bevor du wieder `start` benutzt.

### Sperren

Nr. 55 ist nachgetragen, damit die anderen Nummern bleiben.

| Nr. | Situation | Erwartet | Ergebnis |
|---|---|---|---|
| 19 | Kim ruft an; während es klingelt, das iPhone mit der Seitentaste sperren und warten | **Zu messen:** Klingelt es die vollen 45 s? Die Seitentaste kann auch nur den Klingelton stummschalten; das notieren. Hört es früher auf, ist das bekannt möglich, bitte die Sekunden notieren. Es darf nicht endlos klingeln. | |
| 20 | Wie Nr. 19, dann vom Sperrbildschirm annehmen | Ton in beide Richtungen. Nach dem Entsperren zeigt Trail die Seite des Gesprächs. | |
| 21 | iPhone ruft an, gleich sperren, Kim nimmt nach etwa 20 s an | Das Freizeichen geht weiter, danach Ton in beide Richtungen. | |
| 22 | 20 Minuten Gespräch, gesperrt, dabei eine Aufzeichnung und eine Führung mit Ansage, am besten unterwegs | Der Track hat keine Lücke. Das Gespräch läuft ohne Aussetzer, Trail spricht keine Hinweise dazwischen. Stattdessen kommt jeder Hinweis als Mitteilung **mit Ton und Vibration**, obwohl die Ansage an ist. (Für Abbiegehinweise muss „Abbiegehinweise als Mitteilung“ an sein, für den Ton „Signalton bei Abweichung“.) **Nach** dem Auflegen spricht die Ansage wieder. | |
| 55 | Kims Trail beenden, **auf dem Mac:** `xcrun simctl terminate <gerät> de.zeibig.zerogrid.trail`. iPhone ruft Kim an, das iPhone sofort sperren und die Sekunden zählen | Nach 45 s endet der Anruf von selbst mit „Nicht angenommen“. Ist das iPhone dann noch gesperrt, zeigt es nur die Zeile „Anruf · nicht angenommen“ im Gespräch. **Endet er früher** (etwa nach 30 s), ist die Zeit abgelaufen, die iOS einer App im Hintergrund gibt, und Trail hat deshalb selbst aufgelegt. Das ist **kein Fehler des Netzes** oder des Servers: bitte „Zeit von iOS abgelaufen“ und die Sekunden notieren. Danach Kims Trail wieder starten wie in Schritt 7 (letzter Befehl). | |

### Netz

| Nr. | Situation | Erwartet | Ergebnis |
|---|---|---|---|
| 23 | Im Gespräch das WLAN verlassen (oder ausschalten), das VPN geht an | „Verbindung wird wiederhergestellt …“, dann geht der Ton weiter. Sekunden ohne Ton zählen, dazu die Zeilen aus dem Log. | |
| 24 | Zurück ins WLAN, im selben Gespräch | wie Nr. 23 | |
| 25 | Etwa 30 s Flugmodus, WLAN dabei auch aus | Nach etwa 20 s ohne Ton „Verbindung abgebrochen“, auf beiden Geräten. Keine Seite bleibt hängen. | |
| 26 | Im Gespräch den Server neu starten, **auf dem Server** (angemeldet mit `ssh <server>` vom Linux-Rechner, danach `exit`): `sudo systemctl restart zerogrid-server` | Das Gespräch läuft weiter. Danach entsteht **keine** Zeile; das ist so gewollt. | |
| 27 | Flugmodus, dann auf das Telefon tippen | „Kein Netz – Anruf nicht möglich“, kein Anruf. | |

### Ton

| Nr. | Situation | Erwartet | Ergebnis |
|---|---|---|---|
| 28 | Stumm auf der Seite, dann in der Anzeige von iOS | Beide zeigen dasselbe. Kim hört dich nur, wenn Stumm aus ist. | |
| 29 | Lautsprecher an und aus | Der Ton wechselt, der Knopf zeigt den richtigen Stand. | |
| 30 | Mit Lautsprecher an auflegen, dann neu anrufen | Der Lautsprecher ist wieder aus. | |
| 31 | Bluetooth-Kopfhörer, vorher verbunden und mitten im Gespräch | Der Ton geht dorthin und nach dem Abschalten zurück ans iPhone. | |
| 32 | iPhone ans Ohr halten | Der Bildschirm wird dunkel, am Ohr löst nichts aus. Weg vom Ohr wird er wieder hell. Mit Lautsprecher bleibt er an. | |
| 33 | Wie Nr. 32, vorher Trail zum Home-Bildschirm schicken und wieder öffnen | Dasselbe. Nach dem Auflegen wird der Bildschirm am Ohr nicht mehr dunkel. | |
| 34 | Musik läuft, eine Ansage der Führung oder eine abgespielte Sprachnotiz auch; dann anrufen | Beides verstummt. Springt die Musik für einen Moment an, bevor der Anruf beginnt? Notieren, wie störend es ist. | |
| 35 | Während einer Sprachnotiz (bei laufender Aufzeichnung) einen Anruf annehmen | Die Notiz endet und ist gespeichert. Im Gespräch meldet Trail „Während eines Anrufs geht keine Sprachnotiz“. Einmal auch **ablehnen**: Bekannt ist, dass schon das Klingeln die Notiz abschneidet. Notieren, was gespeichert ist und was der Knopf der Sprachnotiz danach zeigt. | |
| 36 | Führung mit Ansage: kurz vor einem Hinweis auflegen | Ist der Hinweis ganz zu hören, abgeschnitten oder weg? Notieren. | |
| 37 | Freizeichen am Ohr | Ist es zu laut, zu leise oder richtig? | |

### iOS und Berechtigungen

| Nr. | Situation | Erwartet | Ergebnis |
|---|---|---|---|
| 38 | Ein normaler Telefonanruf kommt im Gespräch, einmal ablehnen, einmal annehmen | Abgelehnt: Das Gespräch in Trail geht weiter. Angenommen: Trail legt auf, denn es kann nicht halten. Danach geht ein neuer Anruf in Trail. | |
| 39 | „Nicht stören“ an, Kim ruft an | Das iPhone bleibt still und lehnt nicht ab: Bei Kim klingelt es bis 45 s. Danach steht „Verpasster Anruf“. | |
| 40 | Mikrofon verbieten (iOS-Einstellungen → Apps → ZeroGrid Trail → Mikrofon), dann auf das Telefon tippen | Kein Anruf, aber der Hinweis „Mikrofon in den Einstellungen erlauben“. | |
| 41 | Mikrofon noch verboten, Kim ruft an, annehmen | Das Gespräch steht, du hörst Kim. Die Seite sagt „Kein Zugriff auf das Mikrofon: … hört dich nicht.“ mit „Einstellungen“. | |
| 42 | Im Gespräch aus Nr. 41 auf „Einstellungen“ tippen und das Mikrofon erlauben | Entweder hört Kim dich danach, und der Hinweis ist weg. Oder iOS beendet Trail beim Umschalten und das Gespräch ist weg; das macht iOS oft so. Notieren, was geschieht. | |
| 43 | Im Simulator bei Kim abmelden, während ihr sprecht. Dafür braucht es das Fenster des Simulators, **auf dem Mac:** `open -a Simulator`. Dort die Seite des Gesprächs mit dem Pfeil oben links weglegen, dann Einstellungen → Verbindungen → Konto → „Abmelden“. Öffnet sich kein Fenster: „nicht geprüft“ | Das Gespräch endet auf beiden Geräten. Danach `kim` wieder anmelden. | |
| 44 | Telefon-App des iPhones → Anrufliste | Kein Anruf aus Trail. | |

### Aussehen und Bedienung

| Nr. | Situation | Erwartet | Ergebnis |
|---|---|---|---|
| 45 | Zeilen in Trail und Base ansehen: angenommen, abgelehnt, nicht angenommen, besetzt | In beiden derselbe Wortlaut. Nur „Verpasster Anruf“ zählt als ungelesen. | |
| 46 | Titelzeile im Gespräch | Erst das Telefon, rechts davon „⋯“. Beide lassen sich gut treffen. | |
| 47 | Seite mit dem Pfeil oben links weglegen; dann Karte, Blatt, Einstellungen und Statistik öffnen | Oben steht „Gespräch mit Kim“ mit der Zeit und „Auflegen“. Ein Tipp auf die Worte öffnet die Seite wieder. Ohne Anruf bleibt dort keine leere Fläche. | |
| 48 | Direkt nach dem Weglegen und nach dem Auflegen auf die Karte, eine Liste und in ein Textfeld tippen | Alles darunter reagiert sofort. | |
| 49 | Leiste zusammen mit laufendem Live-Standort | Beide Leisten stehen übereinander, nichts wird verdeckt. | |
| 50 | Hell und dunkel, auch im Gespräch umschalten | Wie im Mockup, Bild 3. Seite und Leiste wechseln mit. | |
| 51 | iPhone im Gespräch drehen, hin und zurück | Quer stehen Name und Knöpfe nebeneinander, nichts ist abgeschnitten. | |
| 52 | Größte Schrift (iOS-Einstellungen → Bedienungshilfen) | Name, Zeit und alle drei Knöpfe sind lesbar und zu treffen, auch „Auflegen“ in der Leiste. Bildschirmfoto machen. | |
| 53 | VoiceOver: Anruf beginnen, Seite durchgehen, stummschalten, auflegen | VoiceOver springt auf die Seite und bleibt dort; nichts von darunter ist zu erreichen. Jeder Knopf hat einen Namen, „Stumm“ und „Lautsprecher“ sagen, ob sie an sind. Das Ende wird genau einmal vorgelesen, auch wenn die Seite weggelegt ist und nur die Leiste es zeigt. Danach ist das Gespräch darunter wieder zu erreichen. | |
| 54 | Karte, Aufzeichnung, Führung, Nachrichten ohne Anruf | Wie vorher. Ansage und Sprachnotizen klingen wie vorher. | |

**Danach aufräumen.** `lea` abmelden, **auf dem Linux-Rechner**:

```sh
cd ~/Coding/zerogrid
cargo run --release -p call-cli -- --data ~/call-cli/lea logout
```

und sperren, **auf dem Server** (angemeldet mit `ssh <server>` vom Linux-Rechner, danach `exit`); gelöscht
wird dabei nichts:

```sh
sudo -u zerogrid /usr/local/bin/zerogrid-server --config /etc/zerogrid/server.toml user disable lea
```

Die Ordner **auf dem Linux-Rechner** können bleiben: `~/call-cli/lea` (nach dem Abmelden ohne Zugang),
`~/zerogrid-lea-anrufe` und, falls es ihn vorher schon gab, `~/zerogrid-lea`. Sie stören dein eigenes Base nicht.
Für einen späteren Test `lea` mit `user enable lea` entsperren und `call-cli` neu anmelden.

## Was noch nicht geht, und das ist richtig so

- **Es klingelt nur, solange Trail vorn ist.** Ist Trail zu, im Hintergrund oder das iPhone vorher
  gesperrt, klingelt nichts. Der Anrufer sieht nach 45 s „Nicht angenommen“, und bei dir steht „Verpasster
  Anruf“. Das Klingeln bei geschlossener App kommt mit Meilenstein 3. Ein Gespräch, das schon läuft, geht
  gesperrt und im Hintergrund weiter.
- Kein Video, kein Halten, keine Gruppen, kein Anruf aus Base oder Android.
- Trail zeigt keine Messwerte an. Sie stehen nur im Log.
- Hinweise der Führung, die während eines Gesprächs gekommen wären, werden nicht nachgeholt.

## Worauf der erste Bau am ehesten stößt

- **WebRTC** (Version 159.0.0, `Calls/RTCSound.swift`, `CallAudio.swift`, `CallRoute.swift`): Die Namen
  wurden an den echten Dateien des Pakets geprüft, bis auf die Methoden, die Fehler werfen
  (`setConfiguration(_:)`, `setConfiguration(_:active:)`, `setActive(_:)`, `overrideOutputAudioPort(_:)`),
  und `didRemove candidates`. Dazu kommt aus AVFoundation `setAllowHapticsAndSystemSoundsDuringRecording(_:)`.
- **Das Paket fehlt in der App:** Stürzt Trail beim Start mit `Library not loaded: …WebRTC` ab, wird das
  Framework nicht mit eingepackt. In `project.yml` steht es wie MapLibre und Valhalla.
- **`Guide/TurnAnnouncer.swift`:** `SystemSpeaker` läuft jetzt auf dem Hauptthread (`@MainActor`), mit
  `nonisolated` an den Rückrufen.
- **`Calls/CallKitSystem.swift`:** `MainActor.assumeIsolated` in den Rückrufen. CallKit ruft auf der
  Hauptwarteschlange, weil `queue: nil` gesetzt ist. Ein Absturz genau dort hieße, dass das nicht stimmt.
- **Eine Warnung zu `allowBluetooth`** (veralteter Name) ist bekannt und harmlos.
- **UI-Tests:** `MessagesUITests` und `LiveUITests` zählen zwei neue Nachrichten im Gespräch mit Kim mit.
  Die neuen Nummern liefen nie. In `CallUITests` blendet die Seite 0,2 s lang aus; die Tests warten, bis ein
  Knopf darunter zu treffen ist.
- **Kein Ton, aber sonst alles gut:** zuerst im Log nach `audio failed` und `no sound within 10 s` sehen,
  dann, ob CallKit den Ton freigibt (`didActivate` in `CallKitSystem.swift`).

## Was unter Linux geprüft wurde und was nicht

**Gelaufen** (Swift: Code von `f231697f`; Rust: `cf6bd10b`, seitdem unverändert):

| Prüfung | Ergebnis |
|---|---|
| `cargo fmt --all --check` | ohne Befund |
| `cargo clippy` wie in der CI | ohne Befund |
| `cargo test --workspace` ohne die Sky-App und ihr Sensor-Plugin, wie in der CI | 3457 bestanden, 0 gescheitert, 4 übersprungen |
| Swift-Tests mit XCTest von Linux | 285 bestanden, 0 gescheitert |

Die Swift-Tests liefen in einem Wegwerf-Ordner außerhalb des Repositorys, gegen den echten Kern. Darin sind alle
neuen Unit-Tests der Anrufe (Ablauf, Reihenfolge des Tons, Zeiten, Netz, Texte, Vorrang des Tons, Freizeichen).
Combine, AVFoundation, CallKit und WebRTC waren Attrappen: **kein Ton, kein echtes CallKit, kein echtes
WebRTC.** `TurnAnnouncerTests`, `DeviationAlertTests` und zehn Fälle aus `MediaControllerTests` liefen als Kopie.

**Nur typgeprüft,** gegen von Hand geschriebene Signaturen: `RTCSound`, `CallViews`, `CallWindow`, `CallSetup` (der
Teil für das iPhone) und das Beobachten des Netzes in `CallNetwork`. Das zeigt, dass der Code in sich stimmt,
nicht, dass Apples Schnittstellen so sind.

**Nur die Schreibweise** (`swiftc -parse` über alle 264 Swift-Dateien, ohne Fehler): die Fernbedienung
`CallRemote`, die Änderungen in `ChatPage`, `MessagesPages`, `LiveViews`, `TrailSheet`, `MapScreen`, `AppStart` und
`ZeroGridTrailApp`, dazu alle UI-Tests.

**Nie gelaufen:** `CallUITests`, die neuen Nummern in `MessagesUITests` und `LiveUITests`, `GuideControllerTests` mit
diesem Stand, ein Anruf von Trail über den echten Server. Auch die Befehle für den Mac in dieser Datei ließen
sich unter Linux nicht ausprobieren.

## Danach

Ergebnis eintragen und hier zurückmelden, am besten mit Nummern („19: 31 Sekunden, 34: rot, …“). Dann kommen
Korrekturen, PR und Merge, jeweils erst mit deinem Okay. Als Nächstes folgt Meilenstein 3, das Klingeln bei
geschlossener App.
