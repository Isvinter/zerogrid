# Ergebnis des Gerätetests: Thermikpunkte (Sky)

Stand: 2026-12-19 · Branch `feature/sky-thermikpunkte`, geprüft ab `983a3a8` · Übergabe
`docs/superpowers/plans/2026-12-18-uebergabe-thermikpunkte-mac.md`

Getestet auf dem Mac (Xcode 27.2, cargo 1.99.1) und dem iPhone 13 Pro Max.

**Zusammenfassung:** Tests, Desktop-Selbsttest und iOS-Build bestanden ohne Korrektur am Code.
Die ersten echten Anfragen an kk7 gingen vom iPhone und kamen an; Marker, Namensnennung, das
Ereignis nach einem Abruf, Aus/An und „Thermik-Speicher leeren“ funktionieren. Die Prüfliste am
iPhone ist grün, soweit sie am Boden prüfbar ist (5 und 6 gehen erst im Flug). Es gibt drei
Funde (unten): kein Abruf im Haus mit einem irreführenden Text, ein falsch erkannter Start auf
der Terrasse (nicht aus diesem Branch) und leere Antworten im Winter ohne Ersatz-Layer. Keiner
davon wurde am Mac geändert.

## Build und Tests am Mac

| Prüfung | Ergebnis |
|---|---|
| `cargo test -p vario-app` | 140 von 140 bestanden. |
| `cargo test -p flight-core -p vario-engine -p sensor-sim` | 368 bestanden, 0 gescheitert. |
| `node --test apps/sky/ui/tests/*.test.js` | 58 von 58 bestanden. |
| Selbsttest 150 s | `Ende: 0`, `script errors: []`. |
| Selbsttest 300 s | `Ende: 0`, `script errors: []`. |
| Selbsttest 300 s dunkel | `Ende: 0`, `script errors: []`. |
| Selbsttest 450 s | `Ende: 0`, `script errors: []`; dazu die Meldung `the connections report did not arrive` (Fund 4). |
| iOS-Build (`cargo tauri ios build --debug --target aarch64 --ci`) | Bestanden. |
| Installation als Update (`devicectl`) | Bestanden beim ersten Versuch. |
| iPhone 1 bis 8 | 1, 2, 3, 4, 7, 8 grün; 5 und 6 am Boden nicht prüfbar (siehe unten). |

### Zeilen des Selbsttests

150 s:

```
hotspots: stock 3 | requests 1 | next ja | cycle ja | picked landing nein | map markers 3 | chosen ring nein | off clears ja
hotspots shown: none
hotspots shown before a thermal: own thermal
hotspots off: at the end at page 167 s | present before not all | setting false | markers 0 -> 0 | ring false -> false | next nein -> nein | requests 1 -> 1 -> 1 (3 s later) | on again true
thermal: view ja | shift ja | hold nein | back nein | tiles hidden ja | tiles back nein | map points 1 | circle svg dots 20
```

300 s, 300 s dunkel und 450 s (alle drei gleich; die Seite tippte bei 274 bzw. 275 s):

```
hotspots: stock 3 | requests 1 | next ja | cycle ja | picked landing ja | map markers 3 | chosen ring ja | off clears ja
hotspots shown: reachable
hotspots shown before a thermal: own thermal
hotspots taps: back -> next -> landing -> back | lines back,next,landing | ⇄ visible true | tapped true | page at 274 s
hotspots off: in the glide at page 281 s | present before all | setting false | markers 3 -> 0 | ring true -> false | next ja -> nein | requests 1 -> 1 -> 1 (3 s later) | on again true
thermal: view ja | shift ja | hold ja | back ja | tiles hidden ja | tiles back ja | map points 1 | circle svg dots 28
```

450 s zusätzlich: `takeoff detected: yes`, `flight phase: airborne · 467 s`,
`glide/wind/landing: 8,7|14 km/h ★★★|1`.

In allen Läufen: `assist thermal as expected: ja`, `banner with circle: clear ja | … | covers nothing`.

## Prüfliste am iPhone

| Schritt | Ergebnis |
|---|---|
| 1. Update über `main` | Grün. Alles noch da; „Thermikpunkte“ aus, Reserve 150 m. |
| 2. Unterseite „Thermikassistent“ | Grün. |
| 3. Einschalten mit Netz am Boden | Grün, aber erst im dritten Anlauf. Im Haus kam kein Abruf (Fund 1), auf der Terrasse erkannte Sky einen Start und holte danach nicht mehr (Fund 2). Weiter weg vom Haus: kein Start, die Zeile füllte sich von selbst (zuerst „40 Punkte“, danach mehr); am Ende lagen 84 Punkte aus 6 Rechtecken im Bestand (Layer `jan_07`). Das Ereignis `hotspots-changed` kam also an. Wie lange es bis zur Zeile dauerte und der Teil mit Flugmodus wurden nicht notiert. |
| 4. Karte mit „Thermik“ | Grün, alle Punkte (Marker, Namensnennung, Nachladen beim Verschieben, „Folgen“ ruhig stehend, hell/dunkel). |
| 5. Der Ring | Am Boden nicht prüfbar (laut Übergabe erst im Flug). |
| 6. Tippen auf die Zeile mit Handschuh | Am Boden nicht prüfbar: Die Assistenzzeile auf „Instrumente“ ist am Boden leer (kein Bart, kein Thermikpunkt, kein Landepunkt). Im Flug. |
| 7. Aus und wieder an | Grün. |
| 8. „Thermik-Speicher leeren“ | Grün. |

## Funde

1. **Im Haus kein Abruf, und der Text sagt etwas anderes.** Im Haus lieferte das iPhone in 5 min
   nur 4 GPS-Fixe, alle ohne Geschwindigkeit (iOS meldet -1, Sky macht daraus „keine“). Die
   Sperre „ruhig am Boden“ (`ground_still`: 10 s Fixe langsamer als 2 m/s, Abstand höchstens
   3 s) wird so nie erfüllt, und es geht keine Anfrage hinaus. Das ist gewollt, aber die Zeile
   sagt „Noch keine Punkte. Braucht Netz am Boden.“, obwohl das Netz da ist und GPS fehlt. Die
   Prüfliste der Übergabe („in einem Raum mit WLAN“) geht daher so nicht. Vorschlag: Text um GPS
   ergänzen (z. B. „Braucht GPS und Netz am Boden.“) und die Prüfliste auf „draußen“ ändern;
   ob die Regel lockerer werden soll (etwa ein Fix ohne Geschwindigkeit am Boden reicht), auf
   Linux entscheiden. Draußen dauerte der erste Fix auf der Terrasse rund 100 s.
2. **Falscher Start auf der Terrasse im Erdgeschoss (Start-/Landeerkennung, nicht aus diesem
   Branch).** Mit Gelände aus der installierten Region erkannte Sky in drei Sitzungen nach
   einander gleich nach „Start“ einen Start und meldete „in der Luft“ bis „Stopp“, ohne Landung.
   Das GPS stand dabei still (0 m zwischen den Fixen, Geschwindigkeit 0,00, Höhe ruhig um 550 m),
   es waren also keine Sprünge. Die Regel „mindestens 20 m über dem Gelände für 5 s“ war erfüllt:
   GPS-Höhe (über dem Meer, `location.altitude`) und Geländemodell lagen dort mindestens 20 m
   auseinander, die Landung (unter 20 m) kam deshalb nie. Folge für die Thermikpunkte: „in der
   Luft“ sperrt jeden Abruf. Dasselbe könnte am Startplatz passieren, wo das Geländemodell am
   steilen Hang leicht 20 m danebenliegt. Weiter weg vom Haus trat es nicht auf. Ob die
   Starterkennung strenger werden muss (z. B. zusätzlich Bewegung oder Steigen verlangen), hängt
   davon ab, wie oft das in der Praxis vorkommt; zuerst am Startplatz beobachten.
3. **Leere Antwort im Winter, kein Ersatz-Layer.** Der erste echte Abruf (Layer `jan_04`, Morgen)
   brachte für die Umgebung des Wohnorts 0 Punkte. Zum Vergleich ein Rechteck um das Brauneck
   (am Mac, einmal je Layer): `jan_04` 19, `jan_all` 21, `all_all` 42, `jul_10` 38 Punkte. Die
   Schnittstelle liefert also; im Januar gibt es im Flachland wenige oder keine Punkte. Sky holt
   nur den gewählten Layer, nie einen Ersatz-Layer (`thermal_layer::fallbacks`), und eine leere
   Antwort sperrt die Gegend für diesen Layer 30 Tage. Mittags (Layer `jan_07`) kamen Punkte.
   Vorschlag für Linux: bei einer leeren Antwort einen Ersatz-Layer holen (zuerst `<monat>_all`,
   dann `all_all`), damit die Rechnung, die die Ersatz-Layer schon kennt, auch welche hat.
4. **Selbsttest 450 s: `the connections report did not arrive`.** Der Bericht der Seite
   „Verbindungen“ kam erst nach der Wartezeit von 20 s an, vollständig und ohne Fehler; der Lauf
   endete mit `Ende: 0`. Hat mit den Thermikpunkten nichts zu tun; die Wartezeit ist auf dem Mac
   wohl knapp. Ob es auf `main` genauso auftritt, wurde nicht geprüft.

## Offen für den ersten Flug

Die Prüfliste für den ersten Flug der Übergabe, dazu Schritt 5 (Ring) und 6 (Tippen mit
Handschuh) von oben. Außerdem am Startplatz auf Fund 2 achten: Meldet Sky vor dem Abflug
„in der Luft“, gibt es keinen neuen Abruf (der gespeicherte Bestand geht trotzdem an die
Rechnung).

## Nachprüfung nach den Korrekturen (19.12.2026)

Geprüft ab `e3011fd` (Fund 1 und 3 auf Linux behoben), Abschnitt „Nachprüfung nach dem
Gerätetest“ der Übergabe.

| Prüfung | Ergebnis |
|---|---|
| `cargo test -p vario-app` | 146 von 146 bestanden. |
| `cargo test -p flight-core -p vario-engine -p sensor-sim` | 371 bestanden, 0 gescheitert. |
| `node --test apps/sky/ui/tests/*.test.js` | 58 von 58 bestanden. |
| Selbsttest 300 s | `Ende: 0`, `script errors: []`; `hotspots:` und `hotspots off:` wie oben (Layer jetzt `jan_07`). |
| iOS-Build und Installation als Update | Bestanden. |
| A. Abruf im Haus | Grün. Nach „Thermik-Speicher leeren“ kamen im Haus Punkte für den angesehenen Ausschnitt auf die Karte. |
| B. Abruf am Standort mit leerem Layer | Grün an einer Stelle mit freiem Himmel. Auf der Terrasse erkannte Sky wieder zweimal einen Start (Fund 2), dort ging B nicht. |
| C. Aus/An, „Thermik-Speicher leeren“ | Grün. |

**Mehr zu Fund 2:** Der Vergleich der GPS-Höhen aller Sitzungen des Tages, alle innerhalb von
etwa 25 m um denselben Ort, zeigt, dass es das GPS an dieser Stelle ist und nicht das
Geländemodell: im Haus 530 m, an der freien Stelle 527 m (839 Fixe, kein Start), auf der Terrasse
550–551 m (Vormittag, drei Sitzungen) und 555–556 m (Nachprüfung, zwei Sitzungen), jeweils mit
Start. Die Terrasse liegt in einer Ecke mit zwei Stockwerken an zwei Seiten und einem Balkon mit
Stahlgeländer darüber; der Himmel direkt über dem Telefon war frei. Die Höhe ist dort um 25 bis
30 m zu hoch und dabei ruhig (eine feste Verschiebung, kein Zittern), so dass „20 m über dem
Gelände“ dauerhaft gilt und keine Landung kommt. An Startplätzen mit freiem Himmel ist das selten
zu erwarten; bisher gab es nie einen falschen Start außer hier. Idee für den eigenen Branch:
die vertikale Genauigkeit von iOS (`verticalAccuracy`, schon an Rust übergeben, nicht im
Sensorlog) mitschreiben und Höhen mit großer Unsicherheit für den Start nicht zählen, statt die
Erkennung allgemein strenger zu machen.
