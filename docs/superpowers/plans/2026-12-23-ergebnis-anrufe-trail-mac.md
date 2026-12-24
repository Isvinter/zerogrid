# Ergebnis Anrufe, Meilenstein 2 (Trail bei offener App), Mac und iPhone

Stand: 2026-12-23 · Branch `feature/anrufe-trail`, gebaut ab `e754aefc` · Übergabe
`docs/superpowers/plans/2026-12-23-uebergabe-anrufe-trail-mac.md`

## Schritte

| Schritt | Ergebnis |
|---|---|
| 2 Server | `"calls":true` |
| 3 Branch | `e754aefc` |
| 4 Kern, Projekt | gebaut, `case call(` vorhanden, `xcodegen` ändert nichts |
| 5 Tests | Unit-Tests 873/873. `CallUITests` 5/5, `MessagesUITests` + `LiveUITests` 11/11. Volle Suite: zwei UI-Tests ohne Bezug zu Anrufen gescheitert (`LocationUITests.testLocationStaysOffUntilAsked`, `MediaEditUITests.testEditTranscribedText`), einzeln wiederholt grün. |
| 6 iPhone | gebaut, als Update installiert |
| 7 Simulator | gebaut, installiert, Mikrofon erlaubt |
| 8 `kim` | angemeldet (Wegwerf-UI-Test) |
| 9 Telefon-Knopf | da |

## Übersetzungsfehler und Korrekturen

- `apps/trail/ZeroGridTrail/Media/MediaController.swift`, Zeile 2: `import Combine` ergänzt (`AnyCancellable` unbekannt).
- `apps/trail/ZeroGridTrail/Media/MediaList.swift`, Zeile 2: dasselbe.

Sonst keine. WebRTC 159.0.0 baute ohne Änderung.

## Prüfliste

| Nr. | Ergebnis |
|---|---|
| 1 | grün. Anzeigen der Reihe nach, Zeit läuft, Ton beide Richtungen, kein Echo. Log Kim: `connected 602 ms`, `first sound 813 ms after open`. |
| 2 | grün. iOS zeigt Kims Namen, danach die Seite des Gesprächs, Ton beide Richtungen. |
| 3 | grün, fünf Messungen unten. |
| 4 | grün. iPhone legt auf: „Beendet“, Zeile „Anruf · 0:20“ mit Uhrzeit. Kim legt auf: am iPhone sofort beendet, „Beendet“, Zeile da. |
| 5 | grün, wie Nr. 1, über Mobilfunk mit VPN. |
| 6 | grün, wie Nr. 2. |
| 7 | grün, fünf Messungen unten. |
| 8 | grün. iPhone: „Abgelehnt“. Kim: Zeile „Anruf abgelehnt · 19:54“. |
| 9 | grün. Kim sieht „Abgelehnt“, Seite schließt, Zeile „Anruf · abgelehnt · 19:55“. Kein Weiterklingeln. |
| 10 | grün. Nach 45 s „Nicht angenommen“. Kim: Zeile „📞 Verpasster Anruf“ in der Liste, Zähler 1 (ungelesen). |
| 11 | grün. Nach 45 s Ende, „Verpasster Anruf“ ungelesen. |
| 12 | grün. Kim: Anrufseite bis 20:03:30, um 20:03:32 weg (Raster 2 s), danach Mitteilung und „Verpasster Anruf“ ungelesen. |
| 13 | grün. Anzeige von iOS sofort weg, „Verpasster Anruf“. |
| 14 | grün. Kim klingelt nicht weiter (erstes Bild 20:05:58 zeigt schon die Liste), bekommt „Verpasster Anruf“ mit Mitteilung, Zähler +1. |
| 15 | grün. Drei Läufe auf den Minutenwechsel, Kim per Fernbedienung um :00,0 / :00,5 / :00,3. Lauf 1 ungültig: Kims Anruf kam zuerst, und „Annehmen“ erschien genau unter dem Finger, der auf das Telefon tippen wollte (Beobachtung: Gefahr, aus Versehen anzunehmen). Lauf 2 und 3: nur das Telefon getippt, **ein** Gespräch nach etwa 1 s ohne Annehmen, **eine** Anzeige von iOS. |
| 16 | grün, mit Hinweis. Bei offenem Trail verdeckt das Banner von iOS (mit „Annehmen“) die Titelzeile mit Telefon und „⋯“. Erster Versuch deshalb über das Banner angenommen. Zweiter Versuch: Banner nach oben weggewischt, dann das Telefon getippt: nimmt an. |
| 17 | grün. Gespräch iPhone–Kim (13:14), Lea ruft per `call-cli` an: `over: busy`, Gespräch ungestört (Log Kim ohne Abriss, lost 0), am iPhone klingelt nichts. |
| 18 | grün. Lea ruft Kim an (`ringing`), iPhone ruft Kim: „Besetzt“, Zeile „Anruf · nicht angenommen“. |
| 19 | grün, mit Hinweis. Ab Werk beendet die Seitentaste unter iOS jeden Anruf, auch einen über CallKit: ein Druck lehnt einen klingelnden ab (Kim sieht „Abgelehnt“) oder beendet einen ausgehenden, ein zweiter sperrt. Das ist die iOS-Einstellung Bedienungshilfen → Tippen → „Beendigung von Anrufen durch die Seitentaste verhindern“ (aus). Mit dieser Einstellung **an**: Kim klingelt bis 43 s „Klingelt …“, bei 46 s „Nicht angenommen“, also die vollen 45 s. Hinweis für die Doku. |
| 20 | grün. Klingeln, sperren, vom Sperrbildschirm angenommen, Ton beide Richtungen, nach dem Entsperren die Seite des Gesprächs. |
| 21 | grün. Angerufen, sofort gesperrt, Kim nimmt nach etwa 24 s an; Freizeichen lief weiter, Ton beide Richtungen. |
| 22 | grün (2026-12-24, unterwegs). Gespräch 13:54–14:21 (etwa 27 min), iPhone gesperrt, Aufzeichnung und Führung mit Ansage: Track ohne Lücke, keine Aussetzer, keine gesprochenen Hinweise im Gespräch, Hinweise als Mitteilung, nach dem Auflegen spricht die Ansage wieder. Log Kim: ein Netzwechsel beim Verlassen des WLANs 13:55:05 (`connected again 2325 ms after the restart`), sonst ohne Abriss; rtt meist unter 40 ms, Spitzen 153/235/553 ms; lost 34 von 82917 Paketen. |
| 23 | grün. Lauf 1 nebenbei (siehe unten): Unterbrechung kaum hörbar. Lauf 2 (Log Kim): `restart begins` 20:49:33.9 ohne `disconnected`, `connected again 1808 ms after the restart`, danach rtt 46 ms. Laut Paketzahl etwa 3,5 s ohne Ton vom iPhone; gehört: kurze Unterbrechung. |
| 24 | grün. `restart begins` 20:49:49.0, `connected again 312 ms after the restart`, rtt wieder 10 ms, keine Pakete fehlen; keine Unterbrechung hörbar. |
| 25 | grün. Flugmodus im Gespräch. iPhone: nach ein paar Sekunden „Verbindung abgebrochen“, Ton weg. Kim (Log und Bilder): `disconnected` 20:56:49.1, „Verbindung wird wiederhergestellt …“ mit laufender Zeit, `failed` 20:56:59.1, „Verbindung abgebrochen“ um 20:57:09, Seite um 20:57:11 zu. Also etwa 20 s nach dem Abriss, keine Seite hängt. |
| 26 | grün nach Korrektur am Server (2026-12-24 abends). Nachtest: iPhone ruft Kim, Kim nimmt an 20:01:28; Server gestoppt 20:02:22 (journalctl), Ton läuft weiter (rtt 9–12 ms, lost 0). iPhone legt etwa 20:02:54 auf: Kim zeigt „Beendet“ um 20:02:55, ohne `disconnected`/`failed` im Log. Beide Seiten „Anruf · 1:29 min · 20:01“. Vorher (2026-12-23): grün, mit Befund. Server-Neustart um 21:02:27, etwa 17 s nach Gesprächsbeginn: Ton läuft ohne Abriss weiter (Log Kim bis 21:04:15 alle 10 s rtt 9–12 ms, lost 0). **Aber:** Danach kommt das Auflegen am iPhone (etwa 21:04:15) bei Kim nicht an. Kim zeigt weiter das Gespräch, dann `disconnected` 21:04:21.7, „Verbindung wird wiederhergestellt …“, `failed` 21:04:31.7; erst danach endet es (etwa 16 s später, ohne „Beendet“). Gegenversuch ohne Neustart (21:09): Kim zeigt etwa 1–2 s nach dem Auflegen „Beendet“, kein `disconnected`. Passt zum Entwurf (nach dem Neustart läuft das Gespräch ohne Server), aber das Auflegen erreicht die andere Seite dann nur über den Abriss. Vorschlag: Ende auch über den Ton-Kanal melden. |
| 27 | grün. Flugmodus, Telefon getippt: „Kein Netz – Anruf nicht möglich“, kein Anruf. |
| 28 | grün. Stumm in Trail und in der Anzeige von iOS zeigen dasselbe, am Mac kommt nur bei Stumm aus etwas an. |
| 29 | grün. Lautsprecher wechselt, Knopf stimmt. |
| 30 | grün. Mit Lautsprecher an aufgelegt, neuer Anruf: Lautsprecher aus. |
| 31 | grün. Ton im Bluetooth-Kopfhörer, nach dem Abschalten am iPhone, nach dem Verbinden wieder im Kopfhörer. |
| 32 | grün. Am Ohr dunkel, nichts ausgelöst, weg vom Ohr hell; mit Lautsprecher bleibt er hell. |
| 33 | grün. Auch nach Home-Bildschirm und zurück; nach dem Auflegen am Ohr nicht mehr dunkel. |
| 34 | grün. Mit Musik (2026-12-23). Mit abgespielter Sprachnotiz (2026-12-24, unterwegs; das iPhone ruft Kim an, Kim nimmt an 14:30:30): Notiz verstummt und springt danach nicht wieder an. Mit einer Ansage der Führung nicht gezielt geprüft (siehe 36). Abgespielte Sprachnotiz auch mit „Kim ruft an“ geprüft (14:44). |
| 35 | grün nach Korrektur (2026-12-24). Nachtest: Sprachnotiz läuft, Kim ruft an (14:46), abgelehnt: der Knopf ist sofort zurück, die Notiz bis zum Klingeln gespeichert. Vorher (2026-12-23) rot: Annehmen: grün. Notiz endet und ist gespeichert, im Gespräch „Während eines Anrufs geht keine Sprachnotiz“. **Ablehnen: rot.** Die Notiz wird beim Klingeln abgeschnitten (angehört: danach nichts mehr drin), aber der Knopf bleibt nach dem Ablehnen „aktiv“, als ob weiter aufgenommen würde; die Notiz muss von Hand beendet werden. Trail beendet die Notiz nur bei `callBegins` (`MediaController`), nicht beim Klingeln. Vorschlag: Notiz schon beim Klingeln (oder bei der Unterbrechung des Mikrofons durch iOS) beenden und speichern. |
| 36 | nicht geprüft: Eine Ansage dauert etwa 1 s, dazwischen liegen Hunderte Sekunden; wegen der GPS-Ungenauigkeit lässt sich der Punkt auch nicht reproduzierbar treffen. Im Alltag weiter beobachten. |
| 37 | grün. Freizeichen am Ohr richtig laut. |
| 38 | grün, mit Hinweis (2026-12-24). Telefonanruf angenommen: Trail legt sauber auf (bei Kim kein Abriss im Log), danach geht ein neuer Anruf in Trail. Abgelehnt: Trail-Gespräch läuft weiter. Hinweis: Im kleinen Banner von iOS bedeutet das rote Symbol beim zweiten Anruf „Beenden & Annehmen“; zweimal aus Versehen so angenommen. Erst über die große Anzeige (Banner antippen) gab es „Ablehnen“. |
| 39 | grün. „Nicht stören“: iPhone still, kein Ablehnen; Kim „Klingelt …“ bis 44 s, „Nicht angenommen“ bei 46 s; danach „Verpasster Anruf“. |
| 40 | grün. Mikrofon verboten, Telefon getippt: kein Anruf, Hinweis „Mikrofon in den Einstellungen erlauben“. |
| 41 | grün. Mikrofon verboten, Kim ruft an, angenommen: Kim zu hören, Hinweis „Kein Zugriff auf das Mikrofon …“ mit „Einstellungen“. Log Kim: `first sound 715 ms` (Pakete kommen an, vermutlich Stille), kein `no sound within 10 s`. |
| 42 | Zweiter erlaubter Ausgang: iOS beendet Trail beim Erlauben des Mikrofons, das Gespräch ist weg, danach die Karte. Kim merkt es nur über den Abriss: `disconnected` 12:45:18.2, „Verbindung wird wiederhergestellt …“, `failed` 12:45:36.3 (etwa 18 s). |
| 43 | nicht geprüft: Auf dem Mac ist keine Simulator-App installiert, es gibt kein Fenster (`open -a Simulator` scheitert). |
| 44 | grün. Anrufliste der Telefon-App ohne Einträge aus Trail. |
| 45 | grün. Base (eigenes Konto und Lea) und Trail zeigen dieselben Zeilen. Kim (Trail) hat die Formen `Anruf · 0:20 min · 19:44`, `Anruf · abgelehnt · …` (als Anrufer), `Anruf abgelehnt · …` (als Angerufener), `Anruf · nicht angenommen · …`, `Verpasster Anruf · …` (auch beim Besetzt aus Nr. 18). Zähler nur für „Verpasster Anruf“. |
| 46 | grün. Telefon links von „⋯“, beide gut zu treffen. |
| 47 | grün. Weggelegt: „Gespräch mit Kim“ mit Zeit und „Auflegen“ über Karte, Blatt, Einstellungen, Statistik; Tipp öffnet die Seite wieder. |
| 48 | grün. Nach dem Weglegen und nach dem Auflegen reagieren Karte, Liste und Textfeld sofort; ohne Anruf keine leere Fläche. |
| 49 | grün. Leiste des Gesprächs und des Live-Standorts übereinander, nichts verdeckt. |
| 50 | grün. Hell/dunkel im Gespräch: Seite und Leiste wechseln mit. |
| 51 | grün. Quer: Name und Knöpfe nebeneinander, nichts abgeschnitten; zurück hochkant ebenso. |
| 52 | grün. Größte Schrift: Name, Zeit und alle drei Knöpfe lesbar und zu treffen, auch „Auflegen“ in der Leiste. |
| 53 | nicht geprüft: VoiceOver wird auf dem iPhone bisher nicht getestet; folgt später. |
| 54 | grün (unterwegs). Karte, Aufzeichnung, Führung, Nachrichten ohne Anruf wie vorher; Ansage und Sprachnotizen klingen wie vorher. |
| 55 | Zeit von iOS abgelaufen, etwa 30 s (gezählt). Kims Trail beendet, iPhone ruft an und wird sofort gesperrt: Ende nach etwa 30 s mit „Nicht angenommen“, nicht nach 45 s. Wie in der Übergabe beschrieben kein Fehler des Netzes. |

Zeit bis zum ersten Ton (`first sound … ms after open`, Log Kim):

| Netz | 1 | 2 | 3 | 4 | 5 |
|---|---|---|---|---|---|
| Heim-WLAN | 813 (iPhone ruft) | 663 (Kim ruft) | 560 (iPhone) | 546 (Kim) | 569 (iPhone) |
| Mobilfunk mit VPN | 699 (iPhone) | 852 (Kim) | 645 (iPhone) | 775 (Kim) | 796 (iPhone) |

Nebenbei Nr. 23 (WLAN → Mobilfunk im Gespräch, Log Kim): `disconnected` 19:50:50.7, `restart begins` +1,0 s,
`connected again 214 ms after the restart` / `1237 ms after the break`, danach rtt 59 ms (vorher 12 ms), lost 0.

## Log vom iPhone

146 Zeilen der Kategorie `call`, **keine Fehlerzeile** (`failed: …`, `CallKit refused`, `audio failed`,
`no sound within 10 s`, `no connection could be made`, `the connection takes no sound`, `the new access was
not taken`: keine).

Erster Ton am iPhone (`first sound … ms after open`), dieselben Anrufe wie oben:

| Netz | 1 | 2 | 3 | 4 | 5 |
|---|---|---|---|---|---|
| Heim-WLAN | 961 | 637 | 663 | 628 | 599 |
| Mobilfunk mit VPN | 856 | 807 | 796 | 801 | 868 |

Netzwechsel:

- Nr. 23, Lauf 1 (19:50): `restart begins` 19:50:46.6, `connected again 5280 ms after the restart`. Am iPhone
  also etwa 5 s, bei Kim 1,2 s ab dem Abriss.
- Nr. 23, Lauf 2 (20:49:33): `connected again 1983 ms` / `1809 ms after the restart`.
- Nr. 24 (20:49:48): `connected again 552 ms` / `331 ms after the restart`.
- Jede `restart begins`-Zeile und jedes `connected again` steht doppelt (zwei Neustarts kurz nacheinander).
- Nach 20:49:49.7 und 20:49:53.4 `restart begins` ohne folgendes `connected again`, obwohl der Ton lief: Wie in
  der Übergabe beschrieben fehlt dann nur die Messung.
- Nr. 25: `restart begins` 20:56:44.0, `disconnected` 20:56:49.8, `failed` 20:56:59.7, danach noch ein
  `restart begins` 20:56:59.7 (nach dem Scheitern; harmlos, aber unnötig).

## Für die Linux-Seite

1. **Nr. 26, Auflegen nach einem Server-Neustart (am Server korrigiert, am 2026-12-24 um 20:02 nachgeprüft: grün):** Nach dem Neustart
   läuft der Ton weiter, aber das Auflegen geht nur über den Server und kommt nicht an. Die andere Seite
   endet erst über `disconnected` → `failed`, etwa 16–18 s später. Vorschlag: Das Ende zusätzlich über die
   Verbindung des Gesprächs selbst melden (zum Beispiel ein Datenkanal oder eine RTCP-BYE-artige Nachricht),
   in Trail, Base und `call-cli` gleich. Die Spezifikation (2026-12-21-anrufe-design.md, Zeilen 152–156 und
   369) sagt bisher nur, dass das Gespräch ohne Server weiterläuft; das Auflegen in diesem Fall fehlt dort.
2. **Nr. 35 ist auf dem Mac korrigiert:** Trail beendet eine Sprachnotiz, sobald iOS das Mikrofon
   unterbricht (`AVAudioSession.interruptionNotification`, Typ `began`), und speichert sie bis dahin.
   Das deckt ein eingehendes Klingeln ab, das abgelehnt wird (dann gibt es kein `callBegins`), aber auch
   Telefonanrufe, Siri und Wecker. Test: `AudioUseTests.testAVoiceNoteIsKeptWhenIOSInterruptsIt`.
3. **Messzeilen im Log:** `restart begins` und `connected again` stehen oft doppelt; nach manchen
   `restart begins` folgt kein `connected again`, obwohl der Ton läuft; nach `failed` kommt noch ein
   `restart begins`. Am Ton ändert das nichts, aber die Zeiten der Netzwechsel lassen sich so schwer lesen.
4. **Für die Anleitung:** Das Banner von iOS verdeckt das Telefon in Trail (wegwischen, Nr. 16).
   In der Werkseinstellung beendet die Seitentaste Anrufe; abschalten unter Bedienungshilfen → Tippen →
   „Beendigung von Anrufen durch die Seitentaste verhindern“ (Nr. 19). Bei einem zweiten Anruf bedeutet
   das rote Symbol im kleinen Banner „Beenden & Annehmen“; „Ablehnen“ steht erst in der großen Anzeige (Nr. 38).
