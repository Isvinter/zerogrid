# Touren von Trail übers Heimnetz an Base senden

Stand 2026-11-30, im Brainstorming mit dem Nutzer entworfen. Baut auf dem Tourpaket
(`2026-11-26-tour-fotos-notizen-export-design.md`), dem Bereich „Touren“
(`2026-11-28-base-ui-touren-design.md`) und der Freigabe im Heimnetz (`core-share`) auf.

Ohne Kennzeichnung sind Einzelheiten Vorschläge von Claude, „(Nutzer)“ kennzeichnet Wünsche und
Entscheidungen des Nutzers.

## Absicht

Touren sollen ohne Umweg über Dateien von Trail nach Base kommen. Das soll sich flüssiger
anfühlen und bei der Vorführung des neuen Stands Eindruck machen (Nutzer).

## Einordnung

Drei Vorhaben, jedes mit eigenem Design (Reihenfolge von Claude vorgeschlagen):

1. **Trail → Base (dieses Dokument):** Kopplung, Senden, Empfang.
2. **Sky → Base:** Flüge in derselben Liste „Touren“ mit Flugdaten in der Seitenleiste. Die
   Liste bekommt Filter nach Tourart und Zeitraum, es zählt der Beginn der Tour (Nutzer). Die
   originale IGC-Datei wird mit aufgehoben.
3. **Flugkarte in Base:** Lufträume zum Zuschalten im Kartenmenü, auf Wunsch automatischer
   Wechsel des Kartenstils je nach angezeigter Tour (Nutzer).

Danach folgt das Brainstorming zum Map-Builder (Nutzer).

## Ziele

**Koppeln**
- Base: **Karten → Im Heimnetz freigeben → „Gerät koppeln“** zeigt bei laufender Freigabe einen
  eigenen QR-Code. Er gilt für ein Gerät und 10 Minuten, höchstens bis der Dialog zugeht. Der
  QR-Code für Karten bleibt unverändert.
- Trail scannt ihn, meldet sich mit dem Gerätenamen und zeigt „Mit Base gekoppelt“. Trail hat
  höchstens eine gekoppelte Base und kann die Kopplung aufheben.
- Base listet die gekoppelten Geräte (Name, gekoppelt am, zuletzt gesendet). Jedes lässt sich
  nach Rückfrage entfernen und kann dann sofort nichts mehr senden.

**Senden** (Nutzer: einzeln und gesammelt, immer per Knopf)
- In der fertigen Tour: „An Base senden“ mit Fortschritt und „Abbrechen“.
- In der Liste: „Neue an Base senden (3)“. Mitgezählt werden Touren, die noch nicht gesendet
  wurden oder seitdem Neues für Base haben. Sie werden nacheinander gesendet, am Ende steht eine
  Zusammenfassung. Die laufende Aufzeichnung ist ausgenommen.
- **Neues für Base** ist nur, was der Import übernehmen kann: neue Fotos und Notizen oder ein
  geänderter Track (dieselben Merkmale wie `differs` in `tour_import.rs`). Ein neuer Name,
  geänderte Texte und Löschungen zählen nicht.
- **Status je Tour:** nicht gesendet, gesendet, „Unvollständig gesendet“, „Neues seit dem
  Senden“, „In Base bestätigen“, „In Base gelöscht“. „Gesendet“ heißt: Base hat den Import oder die Antwort auf die Rückfrage
  bestätigt. Auch ein „Nein“ beim geänderten Track schließt diesen Stand ab.
- **Unvollständig gesendet:** Der vorhandene Import lässt Fotos und Notizen still aus, deren
  Datei fehlt oder unbrauchbar ist. Deshalb prüft Base danach, ob sie alle Medien-IDs aus
  `tour.json` kennt, und meldet, wie viele fehlen. Trail zeigt z. B. „2 Fotos oder Notizen
  nicht übernommen“. Einzeln lässt sich die Tour noch einmal senden. Im Sammelknopf zählt sie
  erst wieder mit, wenn es Neues gibt. Wartet noch eine Antwort, hat „In Base bestätigen“
  Vorrang.
- **Abgleich vorab:** Bevor Trail ein Paket baut, fragt es Base nach dem Stand der Tour. Ist
  alles schon da, auch durch einen früheren Import per Datei, gilt sie ohne Übertragung als
  gesendet. Ist sie in Base gelöscht, überspringt das Sammelsenden sie und zeigt „In Base
  gelöscht“. Einzeln lässt sie sich trotzdem senden, dann fragt Base nach. „Nein“ führt dort
  wieder zu „In Base gelöscht“. Solche Touren zählen im Sammelknopf nicht mit.

**Empfangen**
- Der Empfang läuft über die Freigabe. Neu ist die Option „Beim Start von Base einschalten“,
  voreingestellt **aus**.
- Eine neue Tour erscheint ohne Neuladen in der Liste. Base meldet „Tour ‚Zugspitze‘ von
  ‚iPhone‘ empfangen“ mit dem Knopf **Anzeigen**, der zur Tour wechselt. Ohne Klick bleiben
  Bereich, Auswahl, Karte und eine Notiz in Arbeit unverändert. Ist die Tour gerade offen,
  kommen neue Fotos und Notizen dazu, ohne den Text im Editor zu verändern.
- **Rückfragen stellt Base, Trail wartet nicht darauf.** Es sind die beiden Fragen des
  vorhandenen Imports: geänderten Track übernehmen, gelöschte Tour neu anlegen. Sie stehen mit
  „Ja“ und „Nein“ oben in „Touren“, überdauern einen Neustart und öffnen nie von selbst einen
  Dialog. Beim geänderten Track sind neue Fotos und Notizen schon vor der Antwort da.
- Kommt dieselbe Tour noch einmal, ersetzt das neue Paket ein wartendes älteres. Es gilt immer
  nur die neueste Frage.

## Nicht-Ziele

- Sky, Filter, Flugkarte und Lufträume (Vorhaben 2 und 3).
- Automatisch senden oder im Hintergrund weitersenden, nachdem iOS Trail angehalten hat.
- Nur einzelne fehlende Dateien eines Pakets übertragen.
- Änderungen von Base zurück nach Trail, Abgleich von Namen, Texten und Löschungen.
- Verschlüsselung, Zugriff aus dem Internet, automatisches Finden von Base im Netz.
- Änderungen am Tourpaket (Version 1) oder an den Regeln des Imports.

## Was nicht passieren darf

- Ein Gerät ohne Kopplung kann etwas in Base speichern oder sehr viel Platz belegen.
- Trail zeigt „gesendet“, obwohl Base die Tour nicht sicher gespeichert hat.
- Eine Tour wird doppelt angelegt, oder etwas in Base wird ohne Rückfrage ersetzt.
- Ein Abbruch oder voller Speicher lässt eine halbe Tour in „Touren“ zurück.
- Tourdaten gehen an ein anderes Gerät, das inzwischen die alte Adresse von Base hat und sich
  nicht als die gekoppelte Base ausweisen kann. **Ausnahme, im Heimnetz akzeptiert (Nutzer,
  30.11.2026):** Übernimmt es die Adresse, unmittelbar nachdem sich Base ausgewiesen hat, kann
  es den Inhalt von höchstens einer Anfrage bekommen (höchstens 4 MiB), nie den einer zweiten.
- Karten und Routen lassen sich nicht mehr laden, auch nicht von bisherigen Versionen von Trail
  und Sky, oder sie hängen, weil gerade eine Tour empfangen wird.
- Export und Import als Datei gehen nicht mehr.

## Rahmen

- Die Logik liegt im Rust-Kern: Protokoll, Prüfung und Senden in `core-app`, die Endpunkte in
  `core-share`, die Anbindung an Swift in `core-ffi`. Swift übernimmt Scannen, Bedienung,
  Fortschritt und iOS-Eigenheiten. So kann Sky die Übertragung später mitnutzen.
- `core-storage` wird von Trail und Base benutzt. Eine neue Migration ergänzt nur und ändert
  nichts Vorhandenes. `synced_rev` bleibt dem späteren Server vorbehalten.
- Neue Abhängigkeiten nur für HMAC (Version passend zu `sha2`) und sichere Zufallswerte. Nichts
  Kryptografisches selbst bauen. Alles muss auch für iOS und Android kompilieren (CI).
- Texte deutsch und in Base in `i18n/de.ts`, Code und Kommentare englisch. In Trail wird
  `NSLocalNetworkUsageDescription` um das Senden ergänzt.
- Das Repository ist öffentlich: keine echten Adressen, Schlüssel oder Touren in Tests und Doku.
  Schlüssel stehen nie in Protokollen oder Fehlermeldungen.
- Kern und Base entstehen unter Linux, Trail auf dem Mac.

## Ansätze

- **Gewählt (Nutzer): Trail lädt das fertige Paket in Stücken hoch.** Format und Import sind
  schon getestet, und Sky kann den Weg für IGC-Dateien mitnutzen. Dafür braucht das iPhone
  vorübergehend Platz für das ZIP, und bei neuen Fotos geht das ganze Paket noch einmal durch.
- Base holt das Paket vom iPhone: Fortsetzen gäbe es schon. Base müsste aber das iPhone finden,
  und iOS hält den Server im Hintergrund an.
- Nur Fehlendes senden: schneller beim zweiten Mal, aber Protokoll und Import wären weitgehend
  neu. Der gewählte Weg lässt sich später dahin ausbauen.

**Start des Sendens:** gewählt (Nutzer) einzeln und gesammelt per Knopf. Automatisches Senden
würde oft unfertige Touren schicken, und spätere Namen und Texte übernimmt Base nicht.

**Schutz:** gewählt ist ein eigener Schlüssel je Gerät, der jede Übertragung bestätigt. Die
Daten sind wie heute bei Karten und Routen **nicht verschlüsselt**; wer im selben Netz mitliest,
kann sie sehen. TLS mit eigenem Zertifikat würde das verhindern, macht die Kopplung aber
aufwendiger. README und Dialog raten, die Freigabe in fremden Netzen auszulassen.
Entschieden (Nutzer, 30.11.2026): Im Heimnetz ist keine Verschlüsselung nötig. Sie wird zusammen
mit dem späteren Server für Kartenpakete und Touren geplant und muss fertig sein, **bevor Touren
über das Internet gehen**. Bis dahin darf Base aus dem Internet nicht erreichbar sein.

## Entwurf

### Kopplung und Schutz

- Base hat eine dauerhafte, zufällige Kennung. Je Kopplung erzeugt sie eine Gerätekennung und
  einen Schlüssel aus 32 zufälligen Bytes. Der QR-Code enthält Protokollversion, Adresse, beide
  Kennungen und den Schlüssel und beginnt mit `zerogrid://pair?`. Der Scanner für Karten nimmt
  nur `http(s)` an und lehnt ihn deshalb ab.
- Der Schlüssel geht nie übers Netz. Erst wenn sich Trail mit ihm meldet, ist das Gerät
  gekoppelt und der Code verbraucht. Geht nur die Antwort verloren, darf **dieselbe
  Installation** (eigene Zufallskennung) die Anmeldung innerhalb der 10 Minuten wiederholen, auch wenn der
  Dialog schon zu ist. Wird er **vor** der ersten Anmeldung geschlossen, ist der Code ungültig.
- **Sitzung:** Beide Seiten tauschen Zufallswerte aus und leiten daraus mit HMAC-SHA-256 einen
  Sitzungsschlüssel ab. Zuerst weist sich Base aus. Erst danach schickt Trail Angaben zu Touren.
- Jede weitere Anfrage ist mit Methode, Ziel, steigendem Zähler, Länge und SHA-256 des Inhalts
  signiert. Antworten sind mit Zähler, Status und Inhalt signiert. Damit fallen Änderungen und
  Wiederholungen auf. Verglichen wird in konstanter Zeit.
- Base prüft die Signatur, bevor sie den Inhalt liest, und seine Prüfsumme, bevor sie ihn
  speichert. Sitzungen enden nach 30 Minuten ohne Anfrage und beim Stoppen der Freigabe. Trail
  baut dann eine neue auf, Uploads bleiben erhalten. Anzahl der Sitzungen und Größe jeder
  Anfrage sind begrenzt, auch vor der Anmeldung.
- Beim Entfernen eines Geräts löscht Base Schlüssel, Sitzungen und unfertige Uploads. Schon
  empfangene Touren und wartende Fragen bleiben. Trail erhält danach eine Ablehnung **ohne**
  gültige Signatur. Es rät dann zum erneuten Koppeln, löscht aber von selbst nichts.
- Die Schlüssel liegen in der jeweiligen App-Datenbank, nicht im Tourpaket. Sie erlauben nur
  das Senden von Touren und die Abfrage ihres Stands.

### Adresse

Trail merkt sich die Sendeadresse getrennt von der Kartenadresse, denn Karten können später von
einem anderen Server kommen. Ist Base unter der Sendeadresse nicht erreichbar oder kann sie sich
dort nicht ausweisen, versucht Trail die Kartenadresse. Weist sich dort die gekoppelte Base aus,
wird das die neue Sendeadresse. Hat Base eine neue IP, reicht es also, den Karten-QR-Code neu zu
scannen. Trail folgt keinen HTTP-Weiterleitungen.

**Pflicht, bevor es den Server gibt (Nutzer, 30.11.2026):** Trail sucht Base nur noch unter
Adressen, die ausdrücklich zu ihr gehören. Sonst erführe ein Kartenserver durch die Suche die
Kennungen von Gerät und Installation (aber weder Schlüssel noch Tourdaten).

### Übertragung

1. **Abgleich:** Trail schickt Tour-ID, Merkmale des Tracks und Medien-IDs. Base antwortet mit
   neu, vollständig, Neues vorhanden oder gelöscht. Medien, die in Base gelöscht wurden, gelten
   dort als bekannt. Dieser Schritt ändert nichts. Wurde ein geänderter Track in Base schon
   abgelehnt, zählt der in Trail gemerkte abgeschlossene Stand.
2. **Anmelden:** Trail baut das Paket mit `export_tour` in einem eigenen Ordner, der nicht ins
   Backup kommt. Es meldet Art (`tour`), Tour-ID, Größe und SHA-256 an. Base prüft den freien
   Platz (doppelte Paketgröße plus 1 GiB) und nennt Upload-ID und nächste Position. Dieselbe
   Anmeldung vom selben Gerät liefert denselben Upload.
3. **Hochladen:** nacheinander in Stücken bis 4 MiB, jedes mit seiner Position. Base bestätigt
   ein Stück erst, wenn es sicher geschrieben ist. Ein schon bestätigtes Stück wird noch einmal
   bestätigt, aber nicht noch einmal geschrieben. Passt die Position nicht, nennt Base die
   richtige.
4. **Abschließen:** Base prüft Größe und SHA-256 des Pakets und dass die Tour-ID in `tour.json`
   zur Anmeldung passt. Vor dem Entpacken prüft sie auch die entpackte Größe gegen den freien
   Platz. Danach läuft der vorhandene Import mit `Default` außerhalb der Server-Threads, immer
   nur einer zur selben Zeit. Trail fragt den Stand ab: wird importiert, fertig
   (mit Anzahl fehlender Medien), wartet auf Antwort, abgelehnt oder Fehler.

- **Nach Verbindungsabbruch:** Trail versucht es kurz noch einmal und zeigt dann „Verbindung
  unterbrochen“. Beim nächsten Tipp geht es an der bestätigten Stelle weiter, auch nach einem
  Neustart beider Apps. Hat sich die Tour inzwischen geändert (auch nur Name oder Text) oder
  fehlt das Paket, baut Trail ein neues und beginnt von vorn.
- **„Abbrechen“** löscht das Paket und nach Möglichkeit auch den Upload in Base. Läuft dort
  schon der Import, lässt er sich nicht mehr abbrechen. Dann fragt Trail nur noch das Ergebnis
  ab. Das Paket bleibt, bis Base den vollständigen Empfang bestätigt hat.
- **Neustart von Base:** Unfertige Uploads bleiben, vollständige werden nach dem Start
  importiert. Wegen der festen IDs entsteht auch dann keine zweite Tour, wenn Base genau nach
  dem Import, aber vor dem Speichern des Ergebnisses endet.
- **Aufräumen:** Unfertige Uploads verschwinden nach 7 Tagen ohne neues Stück. Je Gerät gibt es
  höchstens einen; meldet es ein anderes Paket an, wird der alte gelöscht. Ein Paket mit offener
  Frage bleibt bis zur Antwort, andere werden nach dem Import oder einem endgültigen Fehler
  gelöscht. Das letzte Ergebnis je Gerät und Tour bleibt gespeichert.
- **Server:** Von den vier Threads nehmen höchstens zwei Anfragen mit Inhalt an, so bleiben
  Karten und Routen erreichbar. Jede Anfrage hat eine Gesamtfrist, und „Freigabe aus“ bricht
  laufende Übertragungen sofort ab. Ein Import, der schon läuft, wird noch fertig. Ohne
  gekoppeltes Gerät und ohne offene Kopplung bleibt der Server wie heute nur lesbar.

### Trail

- Trail merkt sich je Base-Kennung und Tour den abgeschlossenen Stand (Merkmale des Tracks und
  Medien-IDs), den letzten Status und einen laufenden Upload. Gespeichert wird der Stand **aus
  dem gesendeten Paket**. Was während des Sendens dazukommt, gilt also weiter als neu. Koppelt
  man dieselbe Base neu, bleibt der Status erhalten.
- Das Sammelsenden gleicht jede Tour ab und baut immer nur ein Paket. Scheitert eine Tour an
  ihren Daten, geht es mit der nächsten weiter. Ist Base nicht erreichbar, die Kopplung ungültig
  oder der Speicher voll (auf iPhone oder Base), hört es auf.
- Es läuft nur ein Sendevorgang. Dabei bleibt der Bildschirm an, danach gilt wieder der vorherige
  Zustand. Geht Trail in den Hintergrund, nutzt es die kurze Zeit, die iOS gibt, und unterbricht
  dann sauber. Eine Aufzeichnung läuft dabei ungestört weiter.
- Warten Touren auf eine Antwort in Base, fragt Trail beim Öffnen der Liste nach dem Ergebnis.
  Sonst nimmt Trail für das Senden nur nach einem Tipp Kontakt zu Base auf.
- Ohne Kopplung führt „An Base senden“ zum Scannen. Danach tippt man noch einmal auf Senden.
- Fehler stehen verständlich in Trail, mindestens für: Base nicht erreichbar („Ist die Freigabe
  in Base eingeschaltet?“), Zugriff aufs lokale Netz verboten, nicht gekoppelt, zu wenig Platz
  auf iPhone oder Base, Paket abgelehnt, Version passt nicht.

So könnte die Liste in Trail aussehen:

```
Touren                    [ Neue an Base senden (2) ]
Zugspitze      28.11.     nicht gesendet
Isarrunde      22.11.     Neues seit dem Senden
Blomberg       15.11.     gesendet
```

Und so oben in „Touren“ in Base:

```
„Isarrunde“ von iPhone: Der Track hat sich in Trail geändert.
Track aus Trail übernehmen? Fotos und Notizen bleiben.    [Ja] [Nein]
```

## Meilensteine

Nach jedem Meilenstein anhalten und zeigen. Gepusht wird erst danach und nach Rückfrage.

1. **Kern und Base (Linux):** Kopplung, Empfang, Rückfragen und die fertige Sendelogik im Kern.
   Ein kleines Testprogramm koppelt sich mit dem Inhalt des QR-Codes, sendet ein vorhandenes
   Tourpaket und kann dabei absichtlich abbrechen. So lässt sich Base ohne iPhone prüfen. Dazu
   kommen die FFI-Schnittstelle und eine Übergabe für den Mac.
2. **Trail (Mac):** Koppeln, Senden einzeln und gesammelt, Status, Fehler. Danach der Test vom
   echten iPhone zur echten Base. **Erst dann ist das Vorhaben fertig für die Vorführung.**

## Prüfung

- **Kern und Server, Tests zuerst:** Kopplung (abgelaufen, schon benutzt, Antwort verloren),
  falscher Schlüssel, falsche Base, veränderte und wiederholte Anfragen und Antworten, entferntes
  Gerät, zu große und langsame Anfragen. Dazu Abbruch und Fortsetzen an jeder Stelle, Neustart
  beider Seiten (auch zwischen Import und Ergebnis), falsche Prüfsumme oder Tour-ID, voller
  Speicher, Aufräumen und zwei Geräte zugleich. Karten und Routen bleiben dabei erreichbar.
- **Import und Status:** neue, vollständige, ergänzte, geänderte und gelöschte Tour, ein
  Paket mit fehlender Mediendatei, beide Antworten auf jede Rückfrage, eine neuere Sendung bei offener Frage, Änderungen während des
  Sendens, schon per Datei importierte Touren.
- **Base:** ein Selbsttest für Kopplung, Geräteliste, Empfang, „Anzeigen“, Rückfragen nach einem
  Neustart und eine Notiz in Arbeit. Er braucht wie `OUTDOOR_SELFTEST_TOURS` eigene Datenordner
  und läuft nie mit echten Daten. Die vorhandenen Selbsttests bleiben grün.
- **Trail:** Tests für Scannen, Status, Sammelsenden, Abbruch, Fehler und das Wiederherstellen
  des Bildschirmverhaltens, mit einem Ersatz für das Netz.
- **Von Hand:** vom iPhone eine kleine Tour und eine mit vielen Fotos (mindestens 1 GB) senden,
  dabei WLAN trennen, Trail in den Hintergrund legen und Base neu starten. Danach eine geänderte
  und eine in Base gelöschte Tour senden. Zum Schluss prüfen, ob Karten in Trail und Sky noch
  laden. Base läuft dafür mit einem Testordner.
- README beschreibt Koppeln, Senden, die fehlende Verschlüsselung und die neuen Testbefehle.

## Bleibt dem Bauenden

- Genaue Endpunkte, Nachrichten- und QR-Felder, Tabellen und Aufteilung in Module.
- Genaue Fristen und Grenzen, soweit hier nicht genannt. Sie müssen getestet sein und ein
  Stück von 4 MiB auch über langsames WLAN zulassen.
- Wortlaut weiterer Meldungen, Symbole, Abstände und wo die Kopplung in Trail genau steht
  (Vorschlag: bei den Karten, neben der Adresse von Base).
