# Thermikpunkte von kk7 für ZeroGrid Sky (Thermikassistent, Schritt 2)

Stand: 18.12.2026. Code, Kommentare und Commits auf Englisch, sichtbare Texte auf Deutsch.

## Absicht

Schritt 1 des Thermikassistenten (`2026-12-18-thermikassistent-design.md`) hilft beim Kreisen
und merkt sich die Bärte des laufenden Flugs. Dem Nutzer (A-Schein, kaum Thermikerfahrung)
fehlt aber gerade das Wissen, **wo** er den nächsten Aufwind suchen soll. kk7 hat aus
Millionen Streckenflügen Thermikpunkte berechnet: feste Orte, an denen erfahrungsgemäß
Thermik steht. Sky soll sie als Anhaltspunkt nutzen.

Der Nutzer will im Gleitflug auf „Instrumente“ sehen: **den nächsten Thermikpunkt in
Reichweite, mit Pfeil und Entfernung.** Das Handy hängt im Cockpit oder auf dem
Oberschenkel; die Anzeige muss mit einem Blick lesbar sein.

## Ziele

- Im Gleitflug zeigt die Assistenzzeile den nächsten erreichbaren Thermikpunkt mit Pfeil und
  Entfernung.
- „Erreichbar“ rechnet Sky aus Höhe, Gleitleistung, Wind und Gelände.
- Die Punkte liegen auf dem Gerät; im Flug braucht es kein Netz.
- Der Nutzer muss vor dem Flug an nichts denken: Am Startplatz holt Sky die Punkte der
  Umgebung von selbst (Weg B, Entscheidung des Nutzers).
- Der Nutzer kann von „Zurück zum Bart“ auf den nächsten Thermikpunkt umschalten, auch
  bevor „Zurück zum Bart“ abgelaufen ist (Wunsch des Nutzers: einen Bart gezielt verlassen).
- Die Punkte erscheinen auch auf der Karte.

## Nicht-Ziele

- Kein Vorabladen ganzer Regionen und kein Weg über Base (kk7 verbietet beides).
- Keine Streckenplanung über mehrere Punkte, keine „Skyways“.
- Keine eigenen Thermikpunkte über Flüge hinweg (unverändert zu Schritt 1).
- Kein Ton.
- Keine Ankunftshöhe in der Zeile (nur Pfeil und Entfernung; lässt sich später ergänzen).
- Kein Querformat.

## Was auf keinen Fall passieren darf

- **Ein Punkt wird als erreichbar gezeigt, den der Schirm nicht mit Reserve erreicht.**
  Fehlt eine Zutat der Rechnung (Gelände, Höhe, 3D-Fix), zeigt Sky keinen Punkt. Lieber
  keine Anzeige als eine, die ins Lee oder in den Hang lockt.
- **Eine Anfrage an kk7, solange „Thermikpunkte“ ausgeschaltet ist**, im Flug, oder mehr
  Anfragen, als unten beschrieben.
- **Die Anzeige springt** zwischen zwei Punkten hin und her.
- **Luftraumwarnung oder Zentrierhilfe werden verdrängt**, oder der Landepunkt ist nicht
  mehr erreichbar (er bleibt auf der Karte und ist in der Zeile einen Tipp entfernt).
- **Ein Selbsttest oder Test fragt kk7 wirklich an.**

## Die Daten

kk7 liefert die Punkte als GeoJSON je Kartenausschnitt:
`https://thermal.kk7.ch/api/hotspots/geojson/<key>/<süd>,<west>,<nord>,<ost>?limit=250`.
`<key>` ist derselbe Layer-Schlüssel wie bei der Thermikkarte (`jul_10`, `all_all` …). Jeder
Punkt hat Länge, Breite und `probability` (0 bis 1; am 18.12.2026 abgefragt, die stärksten
Punkte bei Interlaken lagen bei 0,28 bis 0,37). Die Antwort ist nach Wahrscheinlichkeit
absteigend sortiert, eine Höhe gibt es nicht. Der Parameter `src` wird von dieser
Schnittstelle abgelehnt (400); die App nennt sich nur im User-Agent
(`ZeroGrid/<Version> (Sky)`, wie bei den Kacheln).

Lizenz und Namensnennung sind die der Thermikkarte (CC BY-NC-SA 4.0, „Thermik ©
thermal.kk7.ch“); `docs/DATENQUELLEN.md` bekommt die Punkte als eigene Zeile.

## Verhalten

### Wie die Punkte aufs Gerät kommen

Anfragen gibt es nur, wenn die Einstellung „Thermikpunkte“ an ist, Sky am Boden ist und
Netz hat. **Am Boden** heißt: Flugphase „bereit“ oder „gelandet“ **und** seit mindestens
10 s langsamer als 2 m/s über Grund (ein Flug, dessen Start Sky nie erkennt, löst so nichts
aus). Eine Anfrage wird nie begonnen, wenn das nicht gilt; eine Antwort, die erst nach dem
Start eintrifft, wird noch gespeichert. Einen Standort hat Sky nur, während das Vario läuft
(nach „Start“). Zwei Auslöser:

*Spätere Festlegung (Gerätetest, 19.12.2026):* „Langsamer als 2 m/s“ heißt: seit 10 s kein
GPS-Fix mit 2 m/s oder mehr und kein Steigen oder Sinken des Varios ab 0,7 m/s (das hält
einen Flug gesperrt, dessen Start mangels Fix noch nicht erkannt ist). Fixe sind dafür nicht
nötig. Im Haus liefert das iPhone kaum
Fixe und keine Geschwindigkeit; die alte Regel (10 s lang Fixe mit Geschwindigkeit) sperrte
dort jeden Abruf, also auch das Ansehen des Fluggebiets am Vorabend. Ein erkannter Flug
bleibt auch ohne GPS gesperrt.

1. **Am Standort (Weg B):** Hat Sky am Boden einen GPS-Fix und für diesen Ort und den
   aktuellen Layer noch keinen frischen Bestand, holt es **eine** Anfrage: ein Rechteck von
   30 km in jede Richtung um den Standort, `limit=250`. Das sind die 250 stärksten Punkte
   der Umgebung. Erneut erst, wenn der Bestand älter als 30 Tage ist, der Layer wechselt
   oder der Standort mehr als 10 km vom Mittelpunkt des letzten Rechtecks entfernt ist.
2. **Angesehene Karte (Weg A):** Solange die Seite „Karte“ sichtbar ist und der Knopf
   „Thermik“ an ist, holt Sky nach dem Stillstand der Karte (Zoom 9 oder näher) eine Anfrage
   für den sichtbaren Ausschnitt, wenn dieser nicht schon ganz in einem frischen
   gespeicherten Rechteck desselben Layers liegt.
   *Spätere Festlegung (Abschlussprüfung, 19.12.2026):* Der Ausschnitt wird vorher nach
   außen auf ein Raster von 0,05° erweitert (Süden und Westen abgerundet, Norden und Osten
   aufgerundet, höchstens bis ±90°/±180°); geprüft, angefragt und gespeichert wird dieses
   Rechteck. Sonst fragte eine Karte, die am Boden dem eigenen Standort folgt, bei jedem
   GPS-Zittern neu an, wenn der Ausschnitt nicht ganz in einem gespeicherten Rechteck lag.
   Der Ausschnitt wächst so je Seite um höchstens 0,05°.

*Spätere Festlegung (Gerätetest, 19.12.2026):* Im Januar brachte der Morgen-Layer am
Wohnort 0 Punkte. Hat am Standort weder der gewählte Layer noch einer seiner Ersatz-Layer
einen gespeicherten Punkt im Umkreis von 15 km, holt Sky dasselbe Rechteck für den ganzen
Tag der Jahreszeit und, wenn auch das nichts bringt, für das ganze Jahr (höchstens zwei
Anfragen mehr je Ort in 30 Tagen). Für angesehene Ausschnitte nicht. Am Boden zeigt die
Karte, wo der gewählte Layer leer ist, den ersten Ersatz-Layer mit Punkten.

Zusammen höchstens eine Anfrage alle 2 Sekunden. Fehler (kein Netz, HTTP-Fehler) führen zu
einer Pause wie bei den Kacheln (30 s ohne Netz, 10 min bei HTTP-Fehler), nie zu einer
Meldung im Flug.

*Festlegung Claude, dem Nutzer genannt:* Die eine Anfrage am Standort werte ich als Nutzung
für den eigenen Flug und nicht als Vorabladen. Die Regeln von kk7 nennen nur Kacheln für den
angesehenen Ausschnitt. Der Builder ändert daran nichts; sollte kk7 widersprechen, entfällt
Auslöser 1 und Auslöser 2 bleibt.

### Bestand

Sky speichert je Layer die geholten Rechtecke (Grenzen, Zeitpunkt) und ihre Punkte in
`app_data_dir()` neben den Kacheln. Gleiche Punkte aus mehreren Rechtecken zählen einmal.
Der Bestand wird wie die Kacheln nie von selbst gelöscht; „Thermikkarte leeren“ in den
Einstellungen leert ihn mit. Frisch heißt jünger als 30 Tage; ein alter Bestand wird
weiter benutzt, bis ein neuer da ist.

**Layer im Flug:** Es gilt die Wahl der Thermikkarte (automatisch nach Jahreszeit und
Stunden seit Sonnenaufgang, oder fest eingestellt), **festgehalten beim Start** für den
ganzen Flug, damit die Punkte nicht mitten im Flug wechseln. Hat dieser Layer im Umkreis
von 15 km um den Startort keine Punkte, nimmt Sky den ersten Ersatz-Layer der Thermikkarte
(`thermal_layer::fallbacks`), der dort welche hat, ebenfalls für den ganzen Flug.

*Spätere Festlegung (Abschlussprüfung, 19.12.2026):* Die gespeicherten Punkte erreichen
die Rechnung nicht nur am Boden: gleich bei „Start“ des Varios (Layer gewählt für den Ort,
an dem zuletzt geholt wurde) und danach alle 10 s, solange es einen GPS-Fix gibt, auch im Flug. Das ist
keine Anfrage; angefragt wird weiter nur am Boden. Hat beim Start noch kein Layer einen
Punkt im Umkreis von 15 km um den Startort, bleibt die Wahl offen und wird beim ersten Fix
getroffen, zu dem einer einen hat (weiter um den Startort beurteilt); danach gilt sie für den
ganzen Flug. So fliegt auch mit Punkten, wer kurz nach „Start“ abhebt, wessen Seite
schläft (gesperrter Bildschirm), wer das Vario in der Luft neu startet oder „Thermikpunkte“
erst im Flug einschaltet.

### Welcher Punkt gezeigt wird

Sky rechnet nur im Flug, nicht beim Kreisen, mit frischem 3D-Fix, und nur wenn der
Thermikassistent („Thermikassistent“ an) und „Thermikpunkte“ an sind. Ist der Assistent aus,
gibt es auch keine Thermikpunkte.

Kandidaten sind Punkte des Bestands, die

- eine Wahrscheinlichkeit von mindestens 0,15 haben,
- zwischen 300 m und 15 km entfernt sind,
- nicht „abgehakt“ sind (siehe unten),
- nicht näher als 500 m an einer Stelle liegen, an der Sky in diesem Flug einen Bart gemerkt
  hat (das ist derselbe Aufwind; für den gibt es „Zurück zum Bart“). Gemeint ist der Ort
  über Grund, an dem gekreist wurde, nicht der mit dem Wind weitergewanderte Bart; das
  Gedächtnis der Bärte merkt sich diesen Ort dazu, und zwar für den ganzen Flug,
- **erreichbar** sind.

**Erreichbar** heißt: Die Ankunftshöhe über dem Gelände am Punkt ist mindestens die
eingestellte Reserve (Vorgabe 150 m).

- Ankunftshöhe = GPS-Höhe jetzt − Entfernung ÷ Gleitzahl in Richtung des Punkts − Gelände am
  Punkt.
- **Mit Windschätzung:** Sky merkt sich aus dem letzten gültigen Gleiten das Sinken
  (Höhenverlust durch Zeit über das Gleitfenster, nicht aus der gedeckelten Gleitzahl
  zurückgerechnet) und die Geschwindigkeit durch die Luft (Geschwindigkeit über Grund minus
  Wind zu diesem Zeitpunkt). Beides gilt 30 Minuten. Mit dem aktuellen Wind ergibt sich die
  Geschwindigkeit über Grund in Richtung des Punkts, geteilt durch das Sinken die Gleitzahl.
  Kommt der Schirm gegen den Wind nicht voran, ist der Punkt nicht erreichbar. Gibt es kein
  gemerktes Gleiten, rechnet Sky mit üblichen Werten eines Schulschirms (EN-A): 36 km/h
  durch die Luft, 1,2 m/s Sinken.
  *Spätere Festlegung (Abschlussprüfung, 19.12.2026, vom Nutzer bestätigt):* Zwei Teile,
  die zusammen gelten. Erstens zählt das gemerkte Sinken nie günstiger als 1,2 m/s (das
  größere von gemessenem Sinken und 1,2 m/s). Zweitens ist die Gleitzahl mit Wind in jeder
  Richtung nie besser als die des Schulschirms im selben Wind: gerechnet wird mit der
  kleineren von beiden. Kommt der Schulschirm gegen den Wind nicht voran, ist in dieser
  Richtung nichts erreichbar, was auch immer gemessen wurde. Sonst versprachen ein Gleiten
  durch steigende Luft (0,6 m/s Sinken: 8,3 statt 4,2 bei 5 m/s Gegenwind; langsam mit
  7 m/s: 3,3 statt 1,7) oder ein schnelles Gleiten (13 m/s durch die Luft: 6,7 statt 4,2)
  Reichweite, die es nicht gibt. Eine schlechtere Messung macht die Reichweite weiter
  kleiner. (Der Weg
  ohne Windschätzung, ± 30° um den Kurs, bleibt unverändert.)
- **Ohne Windschätzung** (typisch vor dem ersten Bart) nimmt Sky keine Windstille an. Es
  zählt nur die gerade gemessene Gleitzahl über Grund (sie enthält den Wind in Flugrichtung),
  und Kandidaten sind nur Punkte innerhalb von 30° beiderseits des Kurses. Ohne gültiges
  Gleiten und ohne Wind gibt es keinen Punkt.
- Die Gleitzahl ist in beiden Fällen nach oben auf 9 begrenzt, damit Rückenwind oder ein
  kurzer guter Abschnitt keine Reichweite versprechen.
- Liefert das Höhenmodell am Punkt, am Standort oder irgendwo dazwischen nichts, ist der
  Punkt nicht erreichbar.
- Die Gleitbahn zum Punkt muss überall mindestens 50 m über dem Gelände bleiben (geprüft in
  Schritten wie beim Landepunkt; dessen Suche stoppt erst bei 0 m und kann deshalb nicht
  unverändert übernommen werden).

Gezeigt wird der **nächste** Kandidat. Damit die Anzeige ruhig bleibt:

- Der gezeigte Punkt bleibt, solange er Kandidat ist. Ein anderer löst ihn erst ab, wenn er
  mindestens 20 % näher ist, und frühestens 10 s nach dem letzten Wechsel.
- Die Bedingungen für Kandidaten gelten hart, auch für den gezeigten Punkt: Unter der
  Reserve verschwindet er sofort. Gegen Flackern an der Grenze bleibt ein Punkt, der so
  herausgefallen ist, 30 s lang draußen.
- **Abgehakt:** Kommt der Schirm einem Punkt auf 300 m nahe (die Mindestentfernung der Kandidaten; Festlegung Claude nach der Prüfung von Aufgabe 2: bei 150 m zeigte die Zeile nach einem Vorbeiflug in 200 m zurück auf den Punkt), oder erkennt Sky Kreisen
  näher als 300 m an einem Punkt (auch in schwachem Steigen, das keinen Bart ergibt), gilt
  der Punkt für 10 Minuten nicht mehr als Kandidat.

Neu gerechnet wird höchstens einmal je Sekunde; die Geländesuche läuft nicht im Takt des
Varios (wie beim Landepunkt).

### Die Assistenzzeile

Die Zeile hat heute diese Reihenfolge (`assistLine` in `logic.js`): Hinweise zu
Berechtigung und Unterbrechung, Zentrierhilfe beim Kreisen, „Bart …“ (Zurück zum Bart),
Landepunkt. Der Landepunkt ist im Gleitflug fast immer da. Die Luftraumwarnung ist ein
eigenes Banner und nicht Teil der Zeile.

Neu: **„Thermik 1,2 km“** mit Pfeil (Richtung zum Punkt relativ zur Flugrichtung, derselbe
gezeichnete Pfeil wie bei „Bart“), eingereiht **nach „Bart“ und vor dem Landepunkt**.
Entfernung unter 1 km in Metern auf 10 m („Thermik 840 m“), darüber in km mit einer
Nachkommastelle. Ist kein Thermikpunkt mehr erreichbar, steht wieder der Landepunkt da –
also gerade dann, wenn es tief wird. *(Festlegung Claude: Hinter dem Landepunkt wäre die
Anzeige fast nie zu sehen.)*

**Umschalten (Wunsch des Nutzers, von Claude auf den Landepunkt erweitert):** Von den drei
Anzeigen „Bart“, „Thermik“ und Landepunkt steht die vorderste vorhandene in der Zeile. Gibt
es mehr als eine, zeigt die Zeile rechts ein kleines Zeichen „⇄“, und ein Tippen auf die
Zeile wechselt zur nächsten vorhandenen (Bart → Thermik → Landepunkt → Bart). Die ganze
Zeile ist die Tippfläche (Handschuhe). Die Wahl gilt, bis der Pilot wieder tippt, die
gewählte Anzeige wegfällt oder Sky einen neuen Bart merkt; dann steht wieder die vorderste
da. Beim Kreisen gehört die Zeile der Zentrierhilfe, Tippen tut dann nichts. Ist „Zurück zum
Bart“ auf „Aus“, gibt es keine Anzeige „Bart“ und der Wechsel läuft zwischen den übrigen.

### Karte

Ist der Knopf „Thermik“ an, zeigt die Karte die Punkte des aktuellen Layers als kleine
Markierungen, unter Track, Landekreuz und den Bärten des Flugs, klar von diesen
unterscheidbar (Bärte des Flugs: schwarzer Punkt mit weißem Rand und Zahl). Stärkere Punkte
sind deutlicher. Der gerade in der Assistenzzeile gezeigte Punkt ist hervorgehoben, auch
wenn „Thermik“ aus ist. Die Namensnennung von kk7 steht, sobald Punkte zu sehen sind.

### Einstellungen

Auf der Unterseite „Thermikassistent“, unter den Einstellungen von Schritt 1:

- **Thermikpunkte** an/aus, Vorgabe **aus**. Darunter ein Satz: Sky holt dafür am Boden
  Punkte von thermal.kk7.ch für die Umgebung und die angesehene Karte. Aus heißt: keine
  Anfrage, keine Anzeige, keine Markierungen; der Bestand bleibt.
- **Reserve am Thermikpunkt:** 100 / 150 / 200 / 300 m über Grund, Vorgabe 150.
- Eine Zeile zum Bestand: Zahl der gespeicherten Punkte und wann zuletzt für den Standort
  geholt wurde („412 Punkte · Umgebung zuletzt heute 9:40“), damit der Nutzer am Startplatz
  sieht, dass es geklappt hat. Ohne Bestand: „Noch keine Punkte. Braucht Netz am Boden, bei laufendem Vario.“

„Standardwerte“ der Unterseite setzt auch diese Werte zurück (Thermikpunkte aus).

## Ansätze

| Ansatz | Was | Abwägung |
|---|---|---|
| A – nur angesehene Karte | Punkte nur für Ausschnitte, die der Nutzer am Boden mit „Thermik“ ansieht | Eindeutig in den kk7-Regeln; ohne Vorbereitung gibt es im Flug nichts |
| **B – A plus einmal am Standort (gewählt, Entscheidung des Nutzers)** | zusätzlich eine Anfrage für 30 km um den Standort | Keine Vorbereitung nötig; braucht Netz am Startplatz; Auslegung der Regeln siehe oben |
| Punkte als Datei importieren | Nutzer lädt bei kk7 eine Datei und gibt sie Sky | Mehr Handgriffe als die Flächenkarte je brauchte; verworfen |
| Punkte aus den Kacheln ableiten | Maxima der Flächenkarte selbst suchen | Ungenauer als die Punkte von kk7, mehr Rechnung; verworfen |

Für die Auswahl: „nächster erreichbarer“ (gewählt, Wortlaut des Nutzers) statt „stärkster
erreichbarer“ – der nächste ist für einen Anfänger die sichere Wahl, die Stärke wirkt über
die Schwelle 0,15.

## Rahmen

- Rechnung der Auswahl in `flight-core` (reines Modul, keine Zeit außer aus den Proben, kein
  JSON), wie `thermal.rs` und `landing.rs`; Gelände über `terrain::Terrain`.
- Abruf und Bestand in `apps/sky/src-tauri` neben `thermal_cache.rs` (gleicher HTTP-Client,
  gleiche Pausen), Layer-Wahl aus `thermal_layer.rs`.
- Ergebnis im `Status` neben `thermal` (camelCase), die Oberfläche zeichnet nur; Texte und
  Rangfolge in `SkyLogic` (`logic.js`) mit `node --test`.
- Simulator und Selbsttest bekommen fest eingebaute Testpunkte (wie die Testkachel); der
  Selbsttest prüft Zeile, Umschalten, Markierungen und dass ohne Einstellung keine Anfrage
  läuft. Echte Anfragen nur mit `VARIO_SMOKE_KK7=1`.
- Die fünf Prüfbefehle des Projekts vor jedem Commit; Doku in `docs/ALGORITHMEN.md`,
  `docs/DATENQUELLEN.md`, `apps/sky/CLAUDE.md`; Übergabe mit Prüfliste für Mac, iPhone und Flug.

## Dem Builder überlassen

- Dateiformat und Aufbau des Bestands, Abgleich doppelter Punkte.
- Wie die Geländeprüfung der Gleitbahn mit `landing.rs` geteilt wird.
- Aussehen der Markierungen auf der Karte (im Rahmen oben) und des Zeichens „⇄“.
- Wo genau die Rechnung läuft (Prozessor oder Arbeitsfaden der Engine).
- Namen von Feldern, Befehlen und Dateien.

## Erst im Flug zu klären

Schwelle 0,15, Reserve 150 m, die Vorgabewerte des Schulschirms, 20 %/10 s gegen das
Springen und 15 km Höchstentfernung sind übliche Werte ohne Flugerfahrung dahinter. Sie
kommen als benannte Konstanten in den Code und in die Prüfliste für den ersten Flug.
