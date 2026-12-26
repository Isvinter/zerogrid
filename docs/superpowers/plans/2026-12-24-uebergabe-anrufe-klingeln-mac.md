# Übergabe Anrufe, Meilenstein 3 (Klingeln bei geschlossener App), an Mac und iPhone

Stand: 2026-12-24 · Branch `feature/anrufe-klingeln` (von `main` ab `596fd995`) · Plan
`docs/superpowers/plans/2026-12-24-anrufe-meilenstein-3-klingeln.md` · Entwurf
`docs/superpowers/specs/2026-12-21-anrufe-design.md`

Danach klingelt das iPhone auch gesperrt, mit Trail im Hintergrund oder weggewischt, und das Gespräch lässt sich
vom Sperrbildschirm annehmen. Meilenstein 3 ist fertig, wenn Trail auf dem Mac gebaut ist, die Tests laufen und die
Prüfliste durch ist. Gemerged wird erst danach.

**Der neue Swift-Code wurde unter Linux geschrieben und nie für iOS gebaut.** Mit PushKit von Apple ist er noch nie
gelaufen. Übersetzungsfehler sind möglich: beheben und jede Korrektur notieren (Datei, Zeile, was geändert wurde).
Die wahrscheinlichsten Stellen stehen unter [Worauf der erste Bau am ehesten stößt](#worauf-der-erste-bau-am-ehesten-stößt).

## Platzhalter

Das Repository ist öffentlich. Hier stehen deshalb keine echten Adressen und Namen, und auch im Ergebnis
und auf Bildschirmfotos bitte keine. Ersetze, was in spitzen Klammern steht, **samt den Klammern**.

| Platzhalter | Was du einsetzt |
|---|---|
| `<adresse>` | Adresse des Servers mit Port, wie in Trail unter „Verbindungen → Server“ (z. B. `192.0.2.45:8770`) |
| `<server>` | der Name, unter dem du den Server vom Linux-Rechner mit `ssh <server>` erreichst |
| `<iphone>` | die Kennung deines iPhones (Schritt 5 zeigt sie) |

`alex` steht für dein eigenes Konto (iPhone), `kim` für das Testkonto (Simulator), `lea` für ein drittes Konto, das
nur Nr. 19 braucht. Der Simulator heißt in allen Befehlen `"iPhone 17"`.

## Vorbereitung

- **Am Server ist nichts zu tun.** Er weckt für Anrufe schon seit Meilenstein 1.
- **Base und Sky** müssen nicht neu gebaut werden. Es gibt kein neues Datenbank-Schema.
- **Der Simulator ist der Anrufer.** Einen Weckruf für Anrufe kann er nicht empfangen; das Klingeln bei geschlossener
  App zeigt nur das iPhone.
- **Du musst das Passwort von `alex` wissen,** denn Nr. 25 bis 28 melden dich am iPhone ab und wieder an.
- **Kein Testkonto auf dem iPhone,** und Trail dort **nicht löschen**, auch nicht, wenn etwas nicht klingelt: Damit
  wären die Daten von Trail weg.
- **Kopfhörer am Mac** ersparen dir ein Pfeifen, wenn Mac und iPhone im selben Raum stehen.

## Schritte

**Schritt 1, auf dem Mac.** Kann der Server Anrufe, und weckt er?

```sh
curl http://<adresse>/api/v1/status
```

Gut ist: In der Antwort stehen `"calls":true` und `"wake":true`. Sonst hier anhalten und zurückmelden.

**Schritt 2, auf dem Mac,** im Ordner des Repositorys. Alle weiteren Mac-Befehle laufen auch dort:

```sh
git fetch
git checkout feature/anrufe-klingeln
git pull
git log -1 --oneline
```

Gut ist: Die letzte Zeile zeigt den neuesten Commit. Den notieren. Meldet der erste oder zweite Befehl, dass es den
Branch nicht gibt, ist er noch nicht auf GitHub; dann bitte zurückmelden.

**Schritt 3, auf dem Mac.** Kern bauen, dann das Projekt erzeugen (es gibt neue Dateien, deshalb geht es nicht ohne
`xcodegen`):

```sh
apps/trail/scripts/build-core.sh
grep -c "func callWoken" apps/trail/Generated/outdoor_core.swift
(cd apps/trail && xcodegen generate)
git status --short
```

Gut ist: Der zweite Befehl zeigt eine Zahl größer als 0. Der letzte nennt keine Datei, die mit ` M` beginnt.

**Schritt 4, auf dem Mac.** Bauen und testen, in dieser Reihenfolge. Der erste Befehl baut die ganze App;
Übersetzungsfehler kommen also dort:

```sh
apps/trail/scripts/test.sh -only-testing:ZeroGridTrailTests/SharedHostTests
apps/trail/scripts/test.sh -only-testing:ZeroGridTrailTests/CallWakerTests -only-testing:ZeroGridTrailTests/CallPushTests
apps/trail/scripts/test.sh -only-testing:ZeroGridTrailTests/CallControllerTests -only-testing:ZeroGridTrailTests/AppCallSystemTests
apps/trail/scripts/test.sh -only-testing:ZeroGridTrailTests/WakeControllerTests
apps/trail/scripts/test.sh -only-testing:ZeroGridTrailTests
apps/trail/scripts/test.sh -only-testing:ZeroGridTrailUITests/CallUITests
apps/trail/scripts/test.sh
```

Gut ist: Jeder Befehl endet mit `** TEST SUCCEEDED **`. Vier UI-Tests ohne Bezug zu Anrufen wackeln manchmal:
`MapModeUITests.testChooseSectionOnMap`, `RecordingUITests.testSwitchActivityInBar`,
`LocationUITests.testLocationStaysOffUntilAsked`, `MediaEditUITests.testEditTranscribedText`. Scheitert einer davon,
ihn einzeln wiederholen.

**Schritt 5, auf dem Mac,** mit dem iPhone am Kabel und entsperrt. Der Simulator kennt kein PushKit, deshalb baut erst
dieser Befehl den Teil für das iPhone ganz. Trail als Update installieren, die vorhandene App **nicht** löschen:

```sh
(cd apps/trail && xcodebuild build -project ZeroGridTrail.xcodeproj -scheme ZeroGridTrail -destination 'generic/platform=iOS' -derivedDataPath build/iphone -allowProvisioningUpdates)
xcrun devicectl list devices
xcrun devicectl device install app --device <iphone> apps/trail/build/iphone/Build/Products/Debug-iphoneos/ZeroGridTrail.app
```

Gut ist: `** BUILD SUCCEEDED **`, der zweite Befehl nennt dein iPhone mit seiner Kennung, der dritte meldet
`App installed`.

> **Trail auf dem iPhone jetzt noch nicht öffnen, und auch nicht aus Xcode starten.** Der allererste Start nach dem
> Aufspielen ist die Prüfung Nr. 1. Sie lässt sich so nur einmal machen.

**Schritt 6, auf dem Mac,** erst nach den Tests, denn sie setzen die App im Simulator zurück. Trail im Simulator bauen,
installieren und das Mikrofon erlauben:

```sh
xcrun simctl boot "iPhone 17"
(cd apps/trail && xcodebuild build -project ZeroGridTrail.xcodeproj -scheme ZeroGridTrail -destination 'platform=iOS Simulator,name=iPhone 17' -derivedDataPath build/simulator)
xcrun simctl install "iPhone 17" apps/trail/build/simulator/Build/Products/Debug-iphonesimulator/ZeroGridTrail.app
xcrun simctl privacy "iPhone 17" grant microphone de.zeibig.zerogrid.trail
xcrun simctl launch "iPhone 17" de.zeibig.zerogrid.trail
```

Gut ist: Der letzte Befehl nennt eine Zahl hinter `de.zeibig.zerogrid.trail:`. Meldet der erste, dass der Simulator
schon läuft (`current state: Booted`), ist das in Ordnung.

**Schritt 7, im Simulator.** `kim` anmelden, falls nicht mehr angemeldet. Auf dem Mac gibt es kein Fenster des
Simulators; das macht deshalb wie beim letzten Mal die Claude-Sitzung auf dem Mac mit einem Wegwerf-UI-Test. Er gehört
nicht in den Branch.

Einen neuen Einladungscode gibt es, falls nötig, auf dem Server. Dorthin kommst du **vom Linux-Rechner** aus:

```sh
ssh <server>
```

Ab jetzt gelten die Befehle in diesem Fenster **auf dem Server**, bis du dort `exit` eingibst. So geht es auch bei
jedem späteren Block „auf dem Server“.

```sh
sudo -u zerogrid /usr/local/bin/zerogrid-server --config /etc/zerogrid/server.toml user invite kim
```

**Schritt 8.** Bei Kim muss das Gespräch mit dir das oberste sein, denn die Fernbedienung ruft immer den obersten Kontakt
an. Trail auf dem iPhone bleibt dabei zu: Schreib Kim die Nachricht aus **Base auf dem Linux-Rechner**, angemeldet als
`alex`. Ein Bildschirmfoto zeigt, ob es stimmt (**auf dem Mac**):

```sh
xcrun simctl io "iPhone 17" screenshot ~/Desktop/simulator.png
```

**Schritt 9.** Die [Prüfliste](#prüfliste) durchgehen.

## Kim ruft an: die Fernbedienung

**Auf dem Mac.** Trail muss im Simulator laufen und vorn sein. Der erste Befehl ruft an und schreibt die Uhrzeit dazu; die
brauchst du für das Log:

```sh
date +%H:%M:%S; xcrun simctl spawn "iPhone 17" notifyutil -p de.zeibig.zerogrid.trail.call.start
```

Kim legt auf:

```sh
date +%H:%M:%S; xcrun simctl spawn "iPhone 17" notifyutil -p de.zeibig.zerogrid.trail.call.hangup
```

Mit Vorlauf anrufen, hier 30 Sekunden, damit du das iPhone in Ruhe sperren und weglegen kannst:

```sh
sleep 30; date +%H:%M:%S; xcrun simctl spawn "iPhone 17" notifyutil -p de.zeibig.zerogrid.trail.call.start
```

Die Befehle melden nichts zurück. Was Kim sieht, zeigt das Bildschirmfoto aus Schritt 8.

## Weggewischt, im Hintergrund, gesperrt

Das sind drei verschiedene Lagen, und nur eine davon startet Trail ganz neu:

| Lage | So stellst du sie her | Was dabei geschieht |
|---|---|---|
| **weggewischt** | Vom unteren Rand nach oben wischen und in der Mitte halten, bis die offenen Apps als Karten erscheinen. Die Karte von Trail nach oben hinausschieben. | Trail ist beendet. Für den Anruf startet iOS es neu, ohne dass man etwas sieht. |
| **im Hintergrund** | Kurz vom unteren Rand nach oben wischen, bis der Home-Bildschirm da ist. Die Karte von Trail bleibt. | Trail ist angehalten, aber noch da. |
| **gesperrt** | Trail ist offen, dann einmal die Seitentaste. | Wie im Hintergrund, mit Sperrbildschirm. |

**Nach dem Wegwischen Trail nicht mehr öffnen, bevor der Anruf kommt.** Auch kein Tipp auf eine Mitteilung von Trail.
Sonst ist es wieder „im Hintergrund“, und die Prüfung sagt nichts mehr. Ist es doch passiert: neu wegwischen.

**Vor dem Anruf sperren, nicht erst beim Klingeln.** Ab Werk lehnt die Seitentaste einen klingelnden Anruf ab.

## Das Log lesen

Trail schreibt Zeiten in das Systemlog des iPhones, ohne Namen und ohne Kennung des Anrufs. Notiere deshalb die
Uhrzeit jedes Versuchs. Hole das Log nach jedem Block, denn iOS hebt es nicht lange auf.

**Auf dem Mac,** mit dem iPhone am Kabel und entsperrt. Der erste Befehl fragt nach dem Passwort des Macs. Er schreibt in
einen neuen Ordner; gibt es `klingeln1` schon, nimm `klingeln2` (in beiden Befehlen):

```sh
sudo /usr/bin/log collect --device --last 1h --output ~/Desktop/klingeln1.logarchive
/usr/bin/log show ~/Desktop/klingeln1.logarchive --style compact --predicate 'subsystem == "de.zeibig.zerogrid.trail" AND category == "call"'
```

Bitte `/usr/bin/log` ausschreiben: `log` allein meint im Terminal des Macs einen anderen Befehl. Sind mehrere Geräte
verbunden, statt `--device` das hier nehmen: `--device-name "<name>"`, mit dem Namen deines iPhones aus der Liste in
Schritt 5. Liegt ein Versuch länger zurück, statt `1h` zum Beispiel `3h`. Das Archiv enthält das Log des ganzen
iPhones. Gib es nicht weiter und lösche es am Ende; ins Ergebnis kommen nur Zeilen aus dem zweiten Befehl.

| Zeile (Zahlen als Beispiel) | Bedeutung |
|---|---|
| `push arrived` | Der Weckruf von Apple ist da. Alle Zeiten darunter zählen ab hier. |
| `reported after 12 ms` | Trail hat CallKit den Anruf gemeldet. Das muss schnell gehen, sonst beendet iOS die App. |
| `core open after 350 ms` | Trail ist für diesen Anruf neu gestartet, und sein Kern ist offen. **Fehlt, wenn Trail schon lief** (im Hintergrund, gesperrt); das ist richtig. |
| `caller known after 700 ms` | Ein Anruf, der ohne Namen dastand, hat seinen Anrufer bekommen. Ab hier steht der Name da. **Fehlt,** wenn Trail den Anruf schon kannte (Nr. 14), und manchmal beim erneuten Anruf (siehe unten); das ist dann richtig. |
| `core not open after 40 ms` | Der Kern ließ sich nicht öffnen. Erwartet nur vor dem ersten Entsperren (Nr. 32). |
| `CallKit refused: …`, `failed: …` | Ein Schritt ist gescheitert. Die Zeile ins Ergebnis übernehmen. Bei „Nicht stören“ (Nr. 20) kann iOS den Anruf so abweisen; das ist dort richtig. |

**Beim erneuten Anruf** (Nr. 16 bis 19) stehen `push arrived` und `reported after …` für jeden Weckruf da. Ob
`caller known after …` folgt, hängt davon ab, was Trail vom vorigen Anruf weiß:

- Hat Trail von dessen Ende erfahren, ist es ein neuer Anruf, und die Zeile kommt wie sonst.
- Hat iOS Trail vorher angehalten, kennt Trail noch den alten Anruf. Dann zeigt es ihn kurz ohne Namen, beendet ihn und
  zeigt den neuen gleich mit Namen. Die Zeile **fehlt** dann. Entscheidend ist, was auf dem iPhone zu sehen war.

`CallKit refused: ring, …` darf in diesen Nummern nicht vorkommen. Steht es da, die Zeile notieren.

Dazu kommen nach dem Annehmen die bekannten Zeilen `connected …` und `first sound … ms after open`.

**Vom Tipp am Mac bis `push arrived`** vergingen im Versuch vom 2026-12-22 zwischen 0,5 und 3,9 Sekunden. Das ist Apples
Weg, nicht Trail.

**Es klingelt gar nicht?** Dann der Reihe nach:

1. Nicht noch einmal versuchen, sondern erst die Uhrzeit notieren und das Log holen.
2. **Steht `push arrived` da,** kam der Weckruf an; die Zeilen danach zeigen, wie weit Trail kam. Ist Trail dabei
   abgestürzt, liegt auf dem **iPhone** unter **Einstellungen → Datenschutz & Sicherheit → Analyse & Verbesserungen →
   Analysedaten** ein Eintrag, der mit `ZeroGridTrail` beginnt.
3. **Fehlt `push arrived`,** hat iOS Trail nicht geweckt. **Auf dem Server** nachsehen (im Fenster mit `ssh <server>`, nicht
   auf dem Linux-Rechner selbst: Dort käme nur `-- No entries --`):

   ```sh
   sudo journalctl -u zerogrid-server --since "15 min ago" --no-pager
   ```

   Wichtig sind Zeilen mit `wake-up for a call` oder `Apple no longer knows a device`. Steht dort nichts davon, hat der
   Server keinen Fehler gemeldet; dann fehlt vielleicht die Anmeldung des iPhones. Auch das so notieren.
4. Trail auf dem iPhone öffnen, im Netz des Servers, 10 Sekunden warten, wegwischen und noch einmal anrufen lassen.
   Notieren, ob es danach geht.

## Prüfliste

Ergebnisse nach `docs/superpowers/plans/2026-12-24-ergebnis-anrufe-klingeln-mac.md`, mit der Nummer: „grün“, „rot“ und
was zu sehen war, oder „nicht geprüft“ und warum. „Kim ruft an“ und „Kim legt auf“ heißt: Fernbedienung am Mac.

Die Reihenfolge ist so gewählt, dass du selten umstellen musst: erst Mobilfunk, dann alles im Heim-WLAN, dann das Konto,
zuletzt Unterwegs, die langen Sperren und der Neustart. **Wenig Zeit?** Dann Nr. 1 bis 4, 15 bis 18, 25, 26 und 32.

### Block 1: der erste Start, dann Mobilfunk

**Mobilfunk** heißt: am iPhone WLAN in den **Einstellungen** aus, VPN an. Der Mac bleibt im Heim-WLAN.

| Nr. | Situation | Erwartet | Ergebnis |
|---|---|---|---|
| 1 | **Allererster Start nach dem Aufspielen,** siehe unten | Es klingelt, zuerst kurz „ZeroGrid“, dann Kims Name. | |
| 2 | Weggewischt und gesperrt, Kim ruft an. Vom Sperrbildschirm annehmen, wenn der Name da steht. Danach entsperren und Trail öffnen | Ton in beide Richtungen, auch gesperrt. In Trail steht die Seite des Gesprächs. Mit dem Pfeil weggelegt: Karte, Touren und Nachrichten sind da und lassen sich bedienen. | |
| 3 | Im Hintergrund, iPhone entsperrt, Kim ruft an | iOS zeigt das Banner des Anrufs. Annehmen: Ton in beide Richtungen. | |
| 4 | Gesperrt, Trail war offen. Eine Minute warten, dann ruft Kim an | wie Nr. 2 | |
| 5 | Weggewischt und gesperrt, vorher **VPN aus**. Kim ruft an | Es klingelt als „ZeroGrid“, ohne Namen, und hört nach etwa 8 bis 10 s von selbst auf, denn Trail erreicht den Server nicht. Bei Kim steht die ganze Zeit „Ruft an …“, ohne Freizeichen, denn der Server erfährt nicht, dass es klingelt; nach 45 s „Nicht angenommen“. Danach VPN an, Kim ruft wieder an: Es klingelt mit Namen. | |

**So geht Nr. 1, auf dem iPhone:**

1. Trail ist seit Schritt 5 noch nicht geöffnet worden.
2. In den Einstellungen WLAN aus und das VPN aus. Nur wenn sich das VPN von selbst wieder einschaltet, nimm
   stattdessen den Flugmodus (WLAN dabei auch aus).
3. Trail öffnen. Es erreicht den Server jetzt nicht. 10 Sekunden warten.
4. **Ohne Trail zu verlassen** das Kontrollzentrum öffnen (von der oberen rechten Ecke nach unten wischen) und dort das
   VPN einschalten, oder beim zweiten Weg den Flugmodus ausschalten. Noch im Kontrollzentrum nachsehen, dass das VPN
   läuft: am Schalter oder am VPN-Zeichen. **Nicht** in der App „Einstellungen“ nachsehen, denn damit verlässt du Trail.
   Dann das Kontrollzentrum schließen. Trail ist wieder da.
5. Ab dem Moment, in dem das VPN läuft, 20 Sekunden warten. In Trail nichts antippen. Trail fragt den Server in dieser
   Zeit von selbst, auch wenn das Netz erst nach dem Schließen des Kontrollzentrums kommt.
6. Trail wegwischen, iPhone sperren, Kim ruft an.

Klingelt es nicht, ist das ein wichtiger Befund: notieren, dann Trail öffnen, zum Home-Bildschirm gehen, wieder öffnen,
10 Sekunden warten, wegwischen und noch einmal anrufen lassen. Ging der erste Start schon verloren, die Schritte
trotzdem machen und das dazuschreiben.

### Block 2: Heim-WLAN

WLAN wieder an.

| Nr. | Situation | Erwartet | Ergebnis |
|---|---|---|---|
| 6 | wie Nr. 2 | wie Nr. 2 | |
| 7 | wie Nr. 3 | wie Nr. 3 | |
| 8 | wie Nr. 4 | wie Nr. 4 | |
| 9 | Weggewischt und gesperrt, Kim ruft an. **Sofort** annehmen, noch bei „ZeroGrid“ (bis zu drei Versuche; geht es nicht so schnell, „nicht geschafft“) | Der Anruf wird angenommen, der Name folgt, Ton in beide Richtungen. | |
| 10 | Dasselbe, aber sofort **ablehnen** (ohne roten Knopf auf dem Sperrbildschirm: die Seitentaste zweimal drücken) | Es klingelt nicht noch einmal. Kim sieht „Abgelehnt“. | |
| 11 | Ablehnen, wenn der Name da steht | wie Nr. 10 | |
| 12 | Weggewischt und gesperrt, Kim ruft an und legt auf, während es klingelt | Das Klingeln endet gleich. Danach „Verpasster Anruf“. | |
| 13 | Dasselbe, aber Kim legt etwa eine Sekunde nach dem Anrufen auf | Es klingelt gar nicht oder nur kurz. Kein Anruf bleibt stehen. | |
| 14 | Trail ist offen und vorn, Kim ruft an, 10 s klingeln lassen, annehmen | **Eine** Anzeige von iOS, kein zweites Klingeln, auch nicht danach. | |

### Block 3: niemand nimmt an

Heim-WLAN, Trail weggewischt und gesperrt. Zwischen den Nummern Trail **nicht** öffnen.

| Nr. | Situation | Erwartet | Ergebnis |
|---|---|---|---|
| 15 | Kim ruft an, nichts tun, nichts drücken, Sekunden zählen | **Zu messen:** Wie lange klingelt es? Vermutlich etwa 30 s, denn länger lässt iOS Trail im Hintergrund womöglich nicht laufen; höchstens 45 s. Kim hört das Freizeichen bis 45 s, dann „Nicht angenommen“. | |
| 16 | Gleich noch einmal: Sobald das iPhone still ist, legt Kim auf (falls es dort noch klingelt) und ruft sofort wieder an | Es klingelt wieder, mit Kims Namen. Für einen Moment darf „ZeroGrid“ dastehen. | |
| 17 | Wieder nicht annehmen. Fünf Minuten liegen lassen, dann ruft Kim an | wie Nr. 16 | |
| 18 | Kim ruft dreimal hintereinander an und legt jedes Mal nach etwa 10 s auf, niemand nimmt an. Dann ein vierter Anruf | Jeder klingelt, auch der vierte. Den vierten annehmen: Ton in beide Richtungen. | |
| 19 | Falls es `lea` noch gibt: Kims Anruf nicht annehmen, bis das iPhone still ist; Kim legt auf, gleich danach ruft Lea an (siehe unten) | Es klingelt mit **Leas** Namen. Steht vorher ganz kurz Kims Name da, bitte notieren. Bleibt Kims Name stehen: rot. | |

**Für Nr. 19** braucht es das dritte Konto und `call-cli`. Einrichten, anmelden und aufräumen stehen in
`docs/superpowers/plans/2026-12-23-uebergabe-anrufe-trail-mac.md`, unter „das dritte Gerät“ und „Danach aufräumen“. Ist es dir
zu viel, „nicht geprüft“. Der Anruf, **auf dem Linux-Rechner**, mit deinem Anzeigenamen statt `Alex`:

```sh
cd ~/Coding/zerogrid
cargo run --release -p call-cli -- --data ~/call-cli/lea call Alex
```

### Block 4: Einstellungen von iOS

Heim-WLAN, Trail weggewischt und gesperrt.

| Nr. | Situation | Erwartet | Ergebnis |
|---|---|---|---|
| 20 | Drei Anrufe von Kim, keinen annehmen, jeden nach etwa 15 s auflegen: erst normal, dann mit „Nicht stören“ (oder einem Fokus) an, dann wieder aus. Umschalten im Kontrollzentrum, Trail nicht öffnen | Der erste klingelt. Der zweite bleibt still; bei Kim klingelt es trotzdem, es steht **nicht** „Abgelehnt“ da. Der dritte klingelt wieder. | |
| 21 | iOS-Einstellungen → Mitteilungen → ZeroGrid Trail → aus. Kim ruft an | Es klingelt trotzdem. Danach die Mitteilungen wieder einschalten. | |
| 22 | Flugmodus (WLAN auch aus), Kim ruft an, bis 45 s um sind. Dann Flugmodus aus und zwei Minuten warten | Es klingelt nicht, auch nicht nachträglich. Bei Kim steht „Ruft an …“, ohne Freizeichen, nach 45 s „Nicht angenommen“. „Verpasster Anruf“ steht im Gespräch, sobald Trail wieder abgleicht. | |
| 23 | Telefon-App des iPhones → Anrufliste | Kein Anruf aus Trail, auch kein „ZeroGrid“. | |

### Block 5: Abmelden und wieder anmelden

Heim-WLAN. Beim Abmelden fragt Trail, ob deine Touren auf dem iPhone bleiben sollen: **„Behalten“** wählen. Vorher einmal
abgleichen lassen und nachsehen, dass nichts mehr auf den Server wartet.

| Nr. | Situation | Erwartet | Ergebnis |
|---|---|---|---|
| 24 | Vorher zur Kontrolle: weggewischt, Kim ruft an | Es klingelt. | |
| 25 | Am iPhone abmelden: Einstellungen → Konto → „Abmelden“. Trail wegwischen, Kim ruft an | Es klingelt nicht. | |
| 26 | `alex` wieder anmelden, 10 Sekunden warten, wegwischen, Kim ruft an | **Es klingelt wieder,** mit Namen. Wichtig: Hier wird PushKit im selben Lauf aus- und wieder eingeschaltet. | |
| 27 | Flugmodus an (WLAN auch aus), **dann** abmelden, wegwischen, Flugmodus aus. Trail nicht öffnen, Kim ruft an | Es klingelt nicht. Blitzt kurz „ZeroGrid“ auf, bitte notieren; ein Name darf nicht dastehen. | |
| 28 | Trail öffnen, `alex` wieder anmelden, 10 Sekunden warten, wegwischen, Kim ruft an | Es klingelt wieder, mit Namen. | |

### Block 6: unterwegs, lange gesperrt, Neustart

| Nr. | Situation | Erwartet | Ergebnis |
|---|---|---|---|
| 29 | Aufzeichnung läuft, iPhone gesperrt, etwa 10 Minuten gehen. Trail **nicht** wegwischen, das würde die Aufzeichnung beenden. Kim ruft zweimal an: einmal nicht annehmen, einmal annehmen und kurz sprechen | Beide Male klingelt es. Der Track hat keine Lücke, auch nicht bei den Anrufen. | |
| 30 | Weggewischt, im **Heim-WLAN** über eine Stunde gesperrt liegen lassen, dann ruft Kim an | Es klingelt mit Namen. Annehmen: Ton in beide Richtungen. Zeiten aus dem Log. | |
| 31 | Dasselbe im **Mobilfunk** mit VPN | wie Nr. 30 | |
| 32 | iPhone neu starten, **nicht** entsperren, Kim ruft an. Danach entsperren und Trail öffnen (siehe unten) | Der Anruf blitzt kurz als „ZeroGrid“ auf und ist wieder weg. Bei Kim steht „Ruft an …“, ohne Freizeichen, bis zum „Nicht angenommen“ nach 45 s; entsperrst du vorher und öffnest Trail, kann es noch klingeln. **Danach startet Trail normal** und zeigt nicht „Die App kann nicht starten“. | |
| 33 | Direkt nach Nr. 32: wegwischen, sperren, Kim ruft an | Es klingelt wieder normal, mit Namen. | |

**Für Nr. 30 und 31** ruft der Mac nach 61 Minuten von selbst an. `caffeinate` hält ihn dabei wach; am Laptop den Deckel
offen lassen und das Netzteil anstecken. **Auf dem Mac:**

```sh
caffeinate -i sleep 3660; date +%H:%M:%S; xcrun simctl spawn "iPhone 17" notifyutil -p de.zeibig.zerogrid.trail.call.start
```

**Zu Nr. 32:** Vor dem ersten Entsperren verbindet sich das iPhone vermutlich nicht mit dem WLAN. Deshalb Mobile Daten
einschalten und nach dem Neustart nur die PIN der SIM-Karte eingeben, wenn das iPhone danach fragt, **nicht** den Code
des iPhones. Eine Minute warten, dann ruft Kim an. Blitzt gar nichts auf, kam der Weckruf vielleicht nicht durch: notieren,
kein Fehler für sich. Wichtig ist der zweite Teil. Zeigt Trail nach dem Entsperren doch „Die App kann nicht
starten“, zum Home-Bildschirm gehen, wieder öffnen und notieren, ob es dann geht. Danach das Log holen: Erwartet sind
`push arrived`, `reported after …` und `core not open after …`. Fehlen die Zeilen, auch das notieren.

### Zeiten

Aus dem Log, in Millisekunden. In die erste Spalte die Sekunden vom Anruf am Mac bis zum ersten Klingeln, mit der Uhr.

| Nr. | bis zum Klingeln (s) | `reported after` | `core open after` | `caller known after` | `first sound` |
|---|---|---|---|---|---|
| 2 (Mobilfunk, weggewischt) | | | | | |
| 3 (Mobilfunk, Hintergrund) | | | – | | |
| 4 (Mobilfunk, gesperrt) | | | – | | |
| 6 (WLAN, weggewischt) | | | | | |
| 7 (WLAN, Hintergrund) | | | – | | |
| 8 (WLAN, gesperrt) | | | – | | |
| 30 (WLAN, eine Stunde) | | | | | |
| 31 (Mobilfunk, eine Stunde) | | | | | |

## Was so gewollt ist

- Für den ersten Moment steht „ZeroGrid“ statt des Namens: iOS verlangt die Anzeige, bevor Trail fragen kann, wer anruft.
- Es gibt keinen Schalter für Anrufe. Wer angemeldet ist, bei dem klingelt es. Ruhe schafft „Nicht stören“ oder ein Fokus.
- Das gesperrte iPhone kann früher aufhören zu klingeln, als der Anrufer das Freizeichen hört (Nr. 15).
- Klingelt es noch ohne Namen und man tippt in Trail auf das Telefon, steht dort „Du bist schon in einem Anruf“.
- Nach einem Neustart des iPhones klingelt es erst nach dem ersten Entsperren richtig.
- Wurde das Mikrofon noch nie erlaubt und nimmt man gesperrt an, hört der andere nichts, bis Trail vorn ist und iOS
  fragen darf. Auf deinem iPhone ist es längst erlaubt; das lässt sich dort nicht prüfen.
- Kein Video, kein Halten, keine Gruppen, kein Anruf aus Base oder Android.

## Worauf der erste Bau am ehesten stößt

Die Signaturen von PushKit und CallKit wurden unter Linux von Hand geschrieben, aus dem Gedächtnis an Apples Doku.

- **`Calls/CallKitSystem.swift`, `ringNow` und `reported`:** Ob CallKit einen Anruf zeigt, merkt sich Trail selbst und liest es
  nicht aus dem Fehler. Eine Kennung, die beendet oder von CallKit abgewiesen ist, meldet Trail nie wieder; ein neuer Weckruf bekommt
  eine neue. `CallKit refused: ring` im Log heißt also: iOS hat diesen Anruf wirklich nicht gezeigt.
- **`Calls/CallWake.swift`, `handOn`:** `registry?.pushToken(for: .voIP)` soll `Data?` liefern. Offen ist auch, ob es nach dem Aus- und
  Einschalten von `desiredPushTypes` wieder ein gültiges Kennzeichen gibt. Das zeigt Nr. 26.
- **`Calls/CallWake.swift`, `PKPushRegistryDelegate`:** Die drei Methoden sind `nonisolated` und gehen mit
  `MainActor.assumeIsolated` auf den Hauptthread, denn die Registry entsteht mit `queue: .main`. Beschwert sich der
  Compiler über die Isolation, **kein `Task` und kein `await`** einbauen: Der Anruf muss gemeldet sein, bevor
  `didReceiveIncomingPushWith` zurückkehrt, sonst beendet iOS die App. Ein Absturz genau dort hieße, dass PushKit doch
  auf einer anderen Warteschlange ruft.
- **`Calls/CallWaker.swift`:** eine generische Klasse mit `@Sendable`-Closure für das Öffnen des Kerns.
- **`ZeroGridTrailApp.swift`:** Der Teil für das iPhone (`#if targetEnvironment(simulator)` … `#else`) übersetzt erst in Schritt 5.

## Was unter Linux geprüft wurde und was nicht

| Prüfung (Code von `64d553bb`) | Ergebnis |
|---|---|
| Swift-Tests mit XCTest von Linux | 413 bestanden, 0 gescheitert |
| `swiftc -parse` über alle 273 Swift-Dateien unter `apps/` | ohne Fehler |
| Änderungen am Kern und am Server | keine |

**Gelaufen** sind der Ablauf (`CallController`, `CallWaker`), das Anmelden am Server (`CallPush`) und das einmalige Öffnen des Kerns
(`OpenedOnce`), alle mit ihren Unit-Tests. `CallWake` und `CallKitSystem` liefen nur gegen nachgebaute Attrappen von PushKit und
CallKit.

**Nur typgeprüft,** gegen von Hand geschriebene Signaturen: `AppDelegate`, `CallSetup` und die Ansichten der Anrufe.

**Nur die Schreibweise:** `AppStart` und der größte Teil von `ZeroGridTrailApp`, darunter der neue Anlauf nach „Die App kann nicht
starten“ (Nr. 32).

**Nie gelaufen:** ein echter Weckruf für Trail, echtes PushKit und CallKit mit diesem Code, die UI-Tests mit diesem Stand.
Auch die Befehle für den Mac in dieser Datei ließen sich unter Linux nicht ausprobieren.

## Danach

**Zurückschicken:** die Datei `docs/superpowers/plans/2026-12-24-ergebnis-anrufe-klingeln-mac.md` mit

- dem gebauten Commit, den Ergebnissen der Schritte und jeder Korrektur (Datei, Zeile, was geändert wurde);
- der Prüfliste mit Nummern und der Tabelle der Zeiten;
- bei allem, was nicht grün ist: Uhrzeit und die Zeilen aus dem Log.

Keine echten Namen, Adressen oder Kennungen. Dann **auf dem Mac** zuerst nachsehen, was geändert ist:

```sh
git status --short
```

Korrigierte Swift-Dateien einzeln dazunehmen, jede mit `git add` und ihrem Pfad. Dann das Ergebnis:

```sh
git add docs/superpowers/plans/2026-12-24-ergebnis-anrufe-klingeln-mac.md
git commit -m "Record the device check of ringing with Trail closed"
git push
```

**Aufräumen, auf dem Mac.** Das Log-Archiv gehört dem Administrator, deshalb `sudo`; für jedes weitere Archiv mit seiner
Nummer wiederholen:

```sh
sudo rm -r ~/Desktop/klingeln1.logarchive
```

Am **iPhone:** WLAN an, VPN wie sonst, „Nicht stören“ aus, Mitteilungen von Trail an, `alex` angemeldet.

Dann kommen Korrekturen, PR und Merge, jeweils erst mit deinem Okay.
