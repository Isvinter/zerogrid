# Ergebnis Anrufe, Meilenstein 3 (Klingeln bei geschlossener App), Mac und iPhone

Übergabe: `docs/superpowers/plans/2026-12-24-uebergabe-anrufe-klingeln-mac.md`. Gebaut: `cd805926`.

## Schritte

| Schritt | Ergebnis |
|---|---|
| 1 | `"calls":true`, `"wake":true` |
| 2 | `feature/anrufe-klingeln` auf `cd805926` |
| 3 | `build-core.sh` gut; `grep -c "func callWoken"` zeigt 2; `xcodegen generate` ändert keine Datei |
| 4 | `SharedHostTests` 2/2 (erster Bau ohne Übersetzungsfehler); `CallWakerTests` + `CallPushTests` 26/26; `CallControllerTests` + `AppCallSystemTests` 107/107; `WakeControllerTests` 35/35; alle `ZeroGridTrailTests` 954/954; `CallUITests` 5/5; volle Suite: 1 Fehler in `RecordingUITests.testSwitchActivityInBar` (bekannt wacklig), einzeln wiederholt grün |
| 5 | Bau für das iPhone `** BUILD SUCCEEDED **`, ohne Korrektur; `UIBackgroundModes` mit `voip`, Berechtigung `aps-environment` drin; als Update installiert (2026-12-24 abends), Trail bis zur Prüfung Nr. 1 nicht geöffnet |
| 6 | Simulator gebaut, installiert, Mikrofon erlaubt, gestartet |
| 7 | `kim` angemeldet (Wegwerf-UI-Test) |
| 8 | Bei Kim ist das Gespräch mit dir das oberste (vom letzten Anruf; keine neue Nachricht nötig) |

## Übersetzungsfehler und Korrekturen

Keine: Simulator und iPhone bauten den Stand unverändert.

## Prüfliste

| Nr. | Ergebnis |
|---|---|
| 1 | grün (2026-12-25). Allererster Start ohne Netz, VPN im Kontrollzentrum an, 20 s, weggewischt, gesperrt. Kim ruft 16:54:08: es klingelt, erst „ZeroGrid“, dann Kims Name. |
| 2 | grün. Vom Sperrbildschirm angenommen (Kim: `first sound` 16:54:14, 728 ms), Ton in beide Richtungen, danach Seite des Gesprächs in Trail, weggelegt alles bedienbar. Mobilfunk mit VPN. |
| 3 | grün. Im Hintergrund, entsperrt, Kim ruft 16:55:27: Banner von iOS, angenommen, Ton in beide Richtungen (Kim: `first sound` 16:55:32, 877 ms). |
| 4 | grün. Gesperrt mit Trail offen, nach einer Minute ruft Kim 16:57:23: klingelt mit Namen, vom Sperrbildschirm angenommen (Kim: `first sound` 16:57:29, 825 ms). |
| 5 | grün. VPN aus, weggewischt, gesperrt, Kim ruft 16:59:06: klingelt kurz als „ZeroGrid“ ohne Namen und hört von selbst auf. Bei Kim „Ruft an …“ bis 44 s, „Nicht angenommen“ bei 47 s (Bildschirmfotos). Log: `push arrived` 16:59:08.4, `reported after 0 ms`, `core open after 33 ms`, kein `caller known` (Server nicht erreichbar), keine Fehlerzeile. Danach VPN an, Kim ruft 17:01:11: klingelt mit Namen (`caller known after 195 ms`, ohne `core open`: Trail lief seit dem Weckruf davor noch im Hintergrund). |
| 6 | grün. Heim-WLAN ohne VPN, weggewischt, gesperrt, Kim ruft 17:07:00: mit Namen, vom Sperrbildschirm angenommen (Kim: `first sound` 17:07:09), Ton in beide Richtungen, Trail danach bedienbar. Zusätzlich ein Lauf im WLAN **mit** VPN (aus Versehen), ebenfalls grün: Kim ruft 17:04:36, mit Namen, vom Sperrbildschirm angenommen (Kim: `first sound` 17:04:41), Ton in beide Richtungen, Trail danach bedienbar. |
| 7 | grün. Heim-WLAN ohne VPN, im Hintergrund, entsperrt, Kim ruft 17:07:36: Banner, angenommen, Ton in beide Richtungen (Kim: `first sound` 17:07:39). Zusätzlich mit VPN 17:05:29, ebenfalls grün. |
| 8 | grün. Heim-WLAN, gesperrt mit Trail offen, nach einer Minute ruft Kim 17:09:10: mit Namen, vom Sperrbildschirm angenommen (Kim: `first sound` 17:09:21), Ton in beide Richtungen. |
| 9 | Annehmen grün, „sofort bei ZeroGrid“ nicht geschafft: Kim ruft 17:10:02, angenommen, Kim `first sound` 17:10:04,7; Name und Ton da. Ob beim Annehmen noch „ZeroGrid“ stand, war nicht zu sehen: der Name kommt nach etwa 0,2 s (`caller known after` 156–195 ms), schneller als man liest und tippt. |
| 10 | grün. Erst nach Ausschalten von „Beendigung von Anrufen durch die Seitentaste verhindern“ möglich: mit dem Schalter an lehnt die Seitentaste gesperrt nicht ab, und der Sperrbildschirm zeigt nur „Annehmen“ (erster Versuch 17:13:14 lief deshalb bis „Nicht angenommen“). Zweiter Versuch 17:15:44: sofort Kims Name, Seitentaste zweimal, Kim „Abgelehnt“ nach etwa 3 s, kein zweites Klingeln. Beobachtung: der Klingelton beginnt, während der Bildschirm noch schwarz ist. |
| 11 | grün. Kim ruft 17:17:24, abgelehnt mit Name auf dem Schirm (Seitentaste zweimal), Kim „Abgelehnt“ nach etwa 3 s, kein zweites Klingeln. |
| 12 | grün. Kim ruft 17:18:28, legt 17:18:37 während des Klingelns auf: das Klingeln endet gleich, danach „Verpasster Anruf“. |
| 13 | grün. Kim ruft 17:19:03, legt 17:19:05 auf: klingelt kurz, endet gleich, kein Anruf bleibt stehen. |
| 14 | grün. Trail vorn, Kim ruft 17:21:00, etwa 15 s klingeln lassen, angenommen (Kim `first sound` 17:21:15): eine Anzeige, kein zweites Klingeln. Log: kein `push arrived` – Trail erfuhr den Anruf über seine offene Verbindung, so gewollt. |
| 15 | grün. Weggewischt, gesperrt, Kim ruft 17:25:21, niemand nimmt an: am iPhone klingelt es etwa 35–40 s (ohne Stoppuhr geschätzt). Kim „Klingelt …“ bis mindestens 40 s, dann „Nicht angenommen“. Log: `core open after 34 ms`, `caller known after 475 ms`. |
| 16 | grün. Sobald still, Kim ruft wieder an (17:27:14): klingelt mit Kims Namen; „ZeroGrid“ wenn überhaupt zu kurz, um es zu sehen. |
| 17 | grün. Nicht angenommen, fünf Minuten liegen gelassen, Kim ruft 17:33:17: klingelt mit Kims Namen. |
| 18 | grün. Alle vier klingeln. Kim ruft 17:34:17, 17:34:31, 17:34:46 (je etwa 10 s, dann aufgelegt), niemand nimmt an; vierter Anruf 17:35:01 angenommen (Kim `first sound` 17:35:03,8). |
| 20 | grün, mit Hinweis. Normal (17:37:30): klingelt. Mit „Nicht stören“ 41 s später (17:38:11): klingelt **trotzdem** – iOS-Regel „Wiederholte Anrufe erlauben“ (zweiter Anruf derselben Person innerhalb von 3 Minuten). Wiederholt mit „Nicht stören“ knapp 4 Minuten später (17:42:09): still; Log `CallKit refused: ring, code 3` (17:42:12, iOS filtert wegen „Nicht stören“, an dieser Stelle laut Übergabe richtig). Danach ohne „Nicht stören“ (17:43:19): klingelt wieder. Kim jedes Mal „Klingelt …“, nie „Abgelehnt“. |
| 21 | grün. Mitteilungen von Trail aus, Kim ruft 17:44:50: klingelt trotzdem. Mitteilungen danach wieder an. |
| 22 | grün. Flugmodus, Kim ruft 17:47:30: kein Klingeln, auch nicht nachträglich nach Flugmodus aus. Kim „Ruft an …“ ohne Freizeichen bis mindestens 42 s, dann beendet. „Verpasster Anruf“ steht danach im Gespräch. (Erster Versuch 17:46:29 ungültig: Flugmodus war nicht an.) |
| 23 | grün. Anrufliste der Telefon-App ohne Anrufe aus Trail, auch kein „ZeroGrid“. |
| 24 | entfällt als eigener Lauf: Klingeln angemeldet und weggewischt ist mit Nr. 1, 2, 6, 9 belegt. |
| 25 | grün. Abgemeldet („Behalten“), weggewischt, Kim ruft 17:53:17 (15 s): es klingelt nicht. |
| 26 | grün. Wieder angemeldet, 10 s gewartet, weggewischt, Kim ruft 17:56:03: klingelt mit Namen (PushKit im selben Lauf aus und wieder an). |
| 27 | grün. Flugmodus an, dann abgemeldet, weggewischt, Flugmodus aus, Kim ruft 17:57:40 (20 s): klingelt nicht, auch kein „ZeroGrid“. |
| 28 | grün. Wieder angemeldet, 10 s, weggewischt, Kim ruft 17:59:10: klingelt mit Namen. |
| 32 | grün, mit Hinweis. Vor dem ersten Entsperren verlangt iOS 27 erst den Code des iPhones, bevor die SIM-PIN eingegeben werden kann; das iPhone war also ohne Netz (Mobilfunk und WLAN). Kim ruft 18:05:28: nichts blitzt auf, Kim „Ruft an …“ ohne Freizeichen bis mindestens 40 s, dann beendet. Danach entsperrt, Trail startet normal (kein „Die App kann nicht starten“), zeigt „Verpasster Anruf“ von Kim. `core not open after` ließ sich so nicht erzeugen (kein Weckruf ohne Netz). |
| 33 | grün. Direkt nach Nr. 32 weggewischt, gesperrt, Kim ruft 18:08:22: klingelt normal mit Namen. |
| 30 | **rot.** WLAN, Trail eine Stunde im Hintergrund, iPhone gesperrt. Kim ruft 19:10:45: klingelt nur als „ZeroGrid“, kein Name, endet nach etwa 8 s von selbst (nicht angenommen). Log: `push arrived` 19:10:47.336, `reported after 6 ms`; kein `core open`, denn der Prozess (592) lief schon vor dem Weckruf und wurde nur fortgesetzt, Trail war also nicht weggewischt. Kein `caller known`. CallKit-Ende um 19:10:55.345 mit Grund 2 (`remoteEnded`): das ist das `NothingRings` der 8-s-Grenze `timing.woken` in `machine.rs`, ein Welcome vom Server kam also nie an. In den 8 s steht im Trail-Prozess kein Verbindungsversuch, nur drei `com.apple.network:path`-Zeilen. Vermutung für Linux: Nach einer Stunde Pause baut der Kern auf `woken()` die Verbindung nicht neu auf (der alte Socket ist tot, oder die Schleife hängt im Wartezustand). Kims Log im Simulator hat ab 17:36 keine Zeilen mehr, darum fehlt Kims Seite. |
| 30 (Wiederholung) | **rot, derselbe Fehler, diesmal richtig weggewischt.** Trail weggewischt (geprüft im App-Umschalter), gesperrt, WLAN; Start 19:39:24, Kim ruft 20:40:24. Klingelt kurz als „ZeroGrid“, ist weg, bevor man annehmen kann. Log: neuer Prozess (815), `push arrived` 20:40:26.820, `reported after 0 ms`, `core open after 66 ms`, kein `caller known`; CallKit-Ende 20:40:34.887 mit Grund 2, also wieder genau die 8-s-Grenze `timing.woken` ohne Welcome. Kims Anrufvorschau stand dabei bis etwa 20:41:12 (Kim klingelte also weiter, der Server kannte den Anruf). Nach kurzen Pausen (Nr. 2–28, 33) kam der Name nach 0,02–0,6 s. Nach einer Stunde kommt die Verbindung zum Server in 8 s nicht zustande, egal ob Trail weggewischt war oder nicht. Für Linux: im Serverlog nachsehen, ob sich das iPhone 20:40:26–20:40:35 überhaupt meldet (und 19:10:47–19:10:55 beim ersten Versuch). |
| 30 (nach dem Fix auf dem Server) | **grün.** Ursache der roten Versuche war der Weg über den Router; die Regel dagegen liegt auf dem Server (`docs/SERVER.md`). Trail weggewischt, gesperrt, WLAN, VPN aus; Start 22:41:13, Kim ruft 23:41:13: klingelt mit Namen, angenommen, Ton in beide Richtungen. Das iPhone verband sich dabei direkt mit dem Server, nicht über den Router; Log: `push arrived` 23:41:15.257, `reported after 1 ms`, `core open after 53 ms`, `caller known after 197 ms`; Verbindungen zu `<…>:8770` über `en0` antworten sofort (0 wiederholte Pakete). |
| 30 (über Nacht) | **grün.** iPhone von 23:49 bis zum Morgen gesperrt im WLAN, VPN aus; der Server zeichnete die Pakete auf, um den Weg über den Router zu prüfen. Auswertung unter Linux: Das iPhone kam auch hier und den ganzen Tag über direkt, nie über den Router. Die Regel ist damit am iPhone selbst nicht bewiesen, nur mit einem Linux-Rechner auf demselben Umweg (vorher keine Verbindung, danach 40 von 40). Kim ruft 2026-12-26 10:30:00: klingelt mit Namen, angenommen, Ton in beide Richtungen. Log: `push arrived` 10:30:02.473, `reported after 0 ms`, kein `core open` (Trail lief seit dem Anruf um 23:41 noch im Hintergrund), `caller known after 48 ms`; Verbindung über `en0`, keine Wiederholungen. |
| 19 | nicht geprüft. Braucht das dritte Konto `lea`; mit der Linux-Seite abgesprochen, dass es entfällt. |
| 29 | **grün, mit Einschränkung.** Draußen mit dem Longboard, Aufzeichnung läuft, iPhone gesperrt, Trail nicht weggewischt, Mobilfunk. Kim ruft 13:38:02 und 13:42:05: beide Male klingelt es mit Namen; beide Male versehentlich angenommen, Ton in beide Richtungen (am Mac mitgehört). Der Fall „nicht annehmen“ wurde nicht geprüft und kommt beim nächsten ähnlichen Test dran; er hält den Merge nicht auf. Log: `push arrived` 13:38:04.135, `reported after 2 ms`, `caller known after 247 ms`, `first sound 1146 ms after open`, `rtt 92 ms`; 13:42:06.572, `reported after 2 ms`, `caller known after 170 ms`, `first sound 798 ms after open`. Track lückenlos, auch um 13:38 und 13:42 (in Trail angesehen). |
| 31 | **grün.** Mobilfunk mit VPN, WLAN aus, Trail weggewischt, iPhone gesperrt; Start 14:41:18, Kim ruft 15:41:18: klingelt mit Namen, angenommen, Ton in beide Richtungen. |

## Zeiten

„bis zum Klingeln“: vom Befehl am Mac bis `push arrived` (das Klingeln folgt nach `reported after`).

| Nr. | bis zum Klingeln (s) | `reported after` | `core open after` | `caller known after` | `first sound` |
|---|---|---|---|---|---|
| 2 (Mobilfunk, weggewischt) | 2,6 | 0 | 15 | 174 | 900 |
| 3 (Mobilfunk, Hintergrund) | 1,0 | 3 | – | 156 | 839 |
| 4 (Mobilfunk, gesperrt) | 1,6 | 1 | – | 189 | 804 |
| 6 (WLAN, weggewischt) | 2,1 | 0 | 87 | 627 | 674 |
| 7 (WLAN, Hintergrund) | 1,0 | 0 | – | 19 | 631 |
| 8 (WLAN, gesperrt) | 1,0 | 0 | – | 39 | 675 |
| 30 (WLAN, eine Stunde, nicht weggewischt) | – (nur „ZeroGrid“, Ende nach 8 s) | 6 | – | – | – |
| 30 (Wiederholung, weggewischt) | – (nur „ZeroGrid“, Ende nach 8 s) | 0 | 66 | – | – |
| 30 (nach dem Fix, weggewischt) | 2,3 s | 1 | 53 | 197 | – |
| 30 (über Nacht, im Hintergrund) | 2,5 s | 0 | – | 48 | – |
| 31 (Mobilfunk, eine Stunde) | – (kein Log geholt) | | | | |

Log `klingeln1` (16:54–17:01): keine Zeile `CallKit refused` oder `failed`.

Log Block 2 (17:04–17:21): keine Zeile `CallKit refused` oder `failed`. WLAN mit VPN (17:04, 17:05):
`caller known after` 45/44 ms. Ganz neu gestartet (`core open`) hat Trail nur bei Nr. 6 (87 ms) und Nr. 9 (28 ms);
bei Nr. 10 bis 13 fehlt `core open`, Trail lief also noch vom Anruf davor (nicht neu weggewischt). Für das
Klingeln ändert das nichts; die Fälle „weggewischt“ sind mit Nr. 1, 2, 5, 6 und 9 belegt.

Log Blöcke 3 bis 5 (17:25–17:59): außer dem erwarteten `CallKit refused: ring, code 3` bei Nr. 20 keine Zeile
`CallKit refused` oder `failed`.

- Nr. 16 bis 18: Jeder Anruf hat `push arrived`, `reported after` 0–3 ms und `caller known after` 16–44 ms; Trail
  lief jeweils noch vom Anruf davor (kein `core open`). Kein `CallKit refused: ring`.
- Nr. 22 (Flugmodus, 17:47:30): kein `push arrived`, auch nicht nachträglich.
- Nr. 25 (abgemeldet, 17:53:17) und Nr. 27 (im Flugmodus abgemeldet, 17:57:40): kein `push arrived`. Bei Nr. 27
  konnte Trail den Server beim Abmelden nicht erreichen; der Weckruf kam trotzdem nicht an, vermutlich weil iOS
  das Kennzeichen für Weckrufe mit dem Abschalten von PushKit verworfen hat.
- Nr. 26 und 28 (wieder angemeldet, weggewischt): `core open after` 15/16 ms, `caller known after` 108/101 ms.
