# Thermikassistent für ZeroGrid Sky (Schritt 1: Zentrierhilfe und Bärte des Flugs)

Stand: 18.12.2026. Code, Kommentare und Commits auf Englisch, sichtbare Texte auf Deutsch.

## Absicht

Der Thermikassistent ist die letzte Kernfunktion von Sky. Der Nutzer (A-Schein, bisher kaum
Thermikflüge, Ziel Strecke und Hike & Fly) will beim Kreisen Hilfe, den Kreis im besten
Steigen zu halten. Er kann aus eigener Erfahrung noch nicht sagen, was er dafür braucht; er
hat die üblichen Funktionen solcher Assistenten als Vorschlag angenommen.

Das Handy hängt im Flug im Cockpit vor ihm oder mit Klett auf dem Oberschenkel, der Ton
kommt aus dem Lautsprecher. Die Hilfe ist deshalb ein Bild, das mit einem Blick lesbar ist.

Das Vorhaben hat zwei Schritte mit je eigenem Entwurf:

1. **Dieses Dokument:** Zentrierhilfe beim Kreisen, dazu die Bärte des laufenden Flugs
   merken („zurück zum Bart“, Punkte auf der Karte).
2. **Später:** Thermikpunkte von kk7 (feste Orte, an denen erfahrungsgemäß Thermik
   entsteht) als Referenz in Sky. Vom Nutzer gewünscht, hier nicht enthalten.

Der Assistent ist eine Hilfe neben dem, was der Pilot spürt und hört. Sky ist kein
zertifiziertes Instrument. Alle Schwellen sind nur im Simulator geprüft, bis der Nutzer
damit in Thermik geflogen ist.

## Ziele

1. **Kreisbild:** Beim Kreisen zeigt die Seite „Instrumente“ ein Bild des letzten Kreises:
   wo es wie stark stieg und wohin der Kreis verlagert werden sollte.
2. **Empfehlung:** Richtung der Verlagerung, ruhig und nachvollziehbar; die Pfeillänge im
   Bild zeigt, ob wenig oder deutlich zu verlagern ist.
3. **Zurück zum Bart:** Nach dem Verlassen eines Barts zeigt die Assistenzzeile eine Zeit
   lang Richtung und Entfernung zu ihm.
4. **Bärte auf der Karte:** Die Bärte des laufenden Flugs erscheinen als Punkte auf der
   Karte und verblassen mit der Zeit.
5. **Einstellbar:** Ein/Aus, wie lange das Kreisbild nach dem letzten Kreis bleibt, wie
   lange „zurück zum Bart“ gilt (Wunsch des Nutzers: Schwellen einstellbar).

## Nicht-Ziele

- Thermikpunkte von kk7 (Schritt 2).
- Bärte über Flüge hinweg merken. Wenige eigene Bärte sagen wenig; das leistet kk7
  statistisch.
- Ein zusätzlicher Ton („jetzt aufrichten“). Der Vario-Ton sagt schon, wo es steigt, ein
  zweites Signal aus demselben Lautsprecher überlagert sich mit ihm. Später nachrüstbar.
- Bärte anderer Piloten, Steigprofil über die Höhe, Auswertung der Bärte in Base.
- Änderungen an Aufzeichnung, IGC, Abgleich und Server.
- Querformat.

## Was auf keinen Fall passieren darf

- Eine Empfehlung aus zu wenig oder schlechten Daten (kein ganzer Kreis, GPS-Lücke, kaum
  Unterschied im Steigen). Lieber kein Pfeil als ein falscher.
- Die Empfehlung springt von Sekunde zu Sekunde hin und her.
- Die Ansicht wechselt mehrfach kurz hintereinander zwischen Kacheln und Kreisbild.
- Das Kreisbild verdeckt die Luftraumwarnung oder verdrängt den großen Steigwert, die Höhe
  oder den Wind.
- Die Rechnung bremst Vario-Ton, Aufzeichnung oder Luftraumwarnung.
- Der Assistent zeigt etwas am Boden (vor dem Start, nach der Landung).

## Verhalten

### Wann das Kreisbild erscheint

- Nur im Flug (Phase „in der Luft“) und nur, wenn der Assistent eingeschaltet ist.
- Es erscheint, sobald Sky Kreisen erkennt: eine Kursänderung in eine Richtung von
  zusammen mindestens 270° (Festlegung Claude). Vorher bleibt alles wie heute.
- **Aufrichten zum Verlagern beendet das Kreisen nicht.** Genau das verlangt der Assistent
  ja. Pausen im Drehen (Drehrate unter 4°/s) bis 8 s zählen weiter als Kreisen; die
  Kursänderung davor und danach wird zusammengezählt (Festlegung Claude nach der Prüfung).
  Der Assistent hat dafür einen eigenen Zustand und ist nachsichtiger als die
  Windschätzung, die weiter nur saubere ganze Kreise nimmt und ihr Verhalten behält.
- **Kreisen endet**, wenn länger als 8 s nicht gedreht wurde oder die Drehrichtung
  wechselt. Dann läuft die Haltezeit.
- **Haltezeit:** Das Bild bleibt nach dem Ende des Kreisens noch die eingestellte Zeit
  („Kreisansicht bleibt“, Vorgabe 20 s) stehen, damit es beim Wiedereinkreisen nicht hin-
  und herspringt. In der Haltezeit ist es eingefroren: die Punkte des letzten Kreises, kein
  Pfeil, das eigene Dreieck nur, solange es im Bild liegt. Dreht der Pilot in der Haltezeit
  wieder (auch andersherum), gilt das Bild sofort wieder als Kreisen; die Empfehlung kommt,
  sobald wieder ein ganzer Kreis vorliegt. Sonst kommen danach die Kacheln zurück.
  Genauer (Festlegung Claude nach der Schlussprüfung): Ein solches Wiedereindrehen (ab 60°,
  auch das Gegendrehen eines Richtungswechsels) ist vorläufig, bis es 270° erreicht. Solange
  bleibt das eingefrorene Bild stehen, ohne Pfeil. Erreicht es 270°, ist es gewöhnliches
  Kreisen mit neuem Bild. Endet es vorher, läuft die alte Haltezeit mit ihrem ursprünglichen
  Ende weiter (ist sie schon um, verschwindet das Bild sofort); ein vorläufiges Eindrehen
  startet oder verlängert nie eine Haltezeit. Sonst hielten S-Kurven oder Hangsoaring nach
  einem Kreis das Bild ohne Ende fest.
- **GPS-Ausfall oder nur 2D:** Ist der letzte Fix älter als 3 s oder nur 2D, zeigt das Bild
  keinen Pfeil mehr (eingefroren wie in der Haltezeit) und „Zurück zum Bart“ ruht; nach der
  Haltezeit ohne brauchbaren Fix verschwindet es (Festlegung Claude nach der Schlussprüfung).
- Mit der Landung verschwindet es sofort.

### Was das Kreisbild zeigt

Es ersetzt auf „Instrumente“ die Kacheln Tempo, Kurs und Gleitzahl. Der große Steigwert,
die Assistenzzeile sowie die Kacheln Höhe und Wind bleiben. Das Bild nutzt die ganze Breite
und den ganzen Platz zwischen Assistenzzeile und den zwei verbliebenen Kacheln (vom Nutzer
am Entwurf so gewünscht: kein verschenkter Rand).

```
        +2,3 m/s
 ───────────────────────
  ↗  Verlagern
 ───────────────────────
          ● ● ●
       •         ⬤
      ·     ➚     ⬤        ⬤ / ●  starkes Steigen (große Punkte)
      ○     ·      ●       •  ·   schwaches Steigen (kleine Punkte)
      ○           ●        ○      Sinken (hohler Punkt)
       ·         •         ➚      dorthin verlagern (Pfeil ab Kreismitte)
          •  △  •          △      eigener Ort, Flugrichtung nach oben
 ┌──────────┐ ┌──────────┐
 │ 1 840 m  │ │  SW 14   │
 └──────────┘ └──────────┘
```

- **Punkte:** ein Punkt je Messwert (ein GPS-Punkt pro Sekunde) des letzten ganzen
  Kreises. Die Größe zeigt das Steigen, Sinken ist ein hohler Punkt. Keine Farben: die
  Seite bleibt bei hartem Schwarz-Weiß (`--ink` auf `--paper`), hell wie dunkel.
- **Pfeil:** von der Kreismitte zum Steig-Schwerpunkt, also die empfohlene Verlagerung.
  Ohne Empfehlung (siehe unten) kein Pfeil.
- **Ausrichtung:** Die Flugrichtung zeigt nach oben; der eigene Ort ist das Dreieck auf
  dem Kreis. „Rechts vorn“ im Bild ist rechts vorn in der Luft. (Vorschlag Claude, vom
  Nutzer bestätigt; im gezeigten Entwurf zeigte sie noch nach rechts.) Gemeint ist die
  Richtung, in die der Schirm durch die Luft fliegt: Kennt Sky einen Wind, ist „oben“ die
  Bewegung über Grund minus Wind, sonst der Kurs über Grund. Im Wind weichen beide beim
  Kreisen um 30° und mehr voneinander ab (Festlegung Claude nach der Prüfung). Ohne
  Windschätzung gilt ab dem ersten ganzen Kreis die eigene Drift (siehe „Windversatz“) wie
  ein Wind (Festlegung Claude nach der Schlussprüfung). Rust liefert
  diese Richtung in `Status` mit.
- **Maßstab:** Der Kreis füllt das Bild; der Maßstab folgt dem Kreisdurchmesser und ändert
  sich nur gedämpft, damit das Bild nicht pumpt.

### Die Empfehlung

- Grundlage ist der letzte ganze Kreis (die letzten 360° Kursänderung, höchstens 60 s),
  bei jedem neuen GPS-Punkt neu gerechnet. Das Fenster läuft über ein kurzes Aufrichten
  hinweg; direkt nach einem Verlagern mischt es also alte und neue Punkte, und die
  Empfehlung geht über einen Kreis in die neue über. Das ist gewollt (ruhig statt
  sprunghaft).
- **Windversatz:** Der Bart zieht mit dem Wind. Kennt Sky einen Wind (die bestehende
  Schätzung aus Kreisen, egal mit wie vielen Sternen), werden ältere Punkte um Wind × Alter
  verschoben, bevor gerechnet und gezeichnet wird. Ohne Windschätzung nimmt der Assistent
  die Drift aus seinem eigenen letzten ganzen Kreis: die Strecke über Grund vom Ort vor 360°
  Kursänderung bis jetzt, geteilt durch die Zeit dazwischen (wer einen ganzen Kreis durch die
  Luft gedreht hat, ist in der Luftmasse wieder am Anfang). Eine Windschätzung geht immer
  vor; ohne ganzen Kreis wird nichts verschoben (dann gibt es auch keine Empfehlung). Ohne
  diese Regel schwenkte der Pfeil im ersten Bart bei 4 m/s Wind je Kreis um bis zu 45° und
  zeigte bei 6 m/s zeitweise entgegengesetzt, solange die Windschätzung noch keinen
  sauberen Kreis hatte (Festlegung Claude nach der Schlussprüfung; vorher hieß es „Ohne
  Wind wird nichts verschoben.“).
- **Verzug des Varios:** Der Steigwert hinkt dem Ort hinterher (Filter und Dämpfung). Jeder
  Steigwert wird dem Ort zugeordnet, an dem der Pilot kurz vorher war. Die Größe des
  Verzugs legt der Builder aus dem Filter fest und prüft sie im Simulator.
- **Schwerpunkt:** Jeder Punkt zählt mit seinem Steigen über dem schwächsten Wert des
  Kreises. Kreismitte = Mittel der Orte; Versatz = Schwerpunkt minus Kreismitte.
- **Nur Richtung, keine Meter.** Der Versatz ist nie größer als der Kreisradius und bei
  gleichmäßigem Gefälle etwa der halbe Radius; er sagt, wohin, aber nicht verlässlich, wie
  weit der Kern entfernt ist. Eine Meterzahl wäre vorgetäuschte Genauigkeit (Festlegung
  Claude nach der Prüfung; der gezeigte Entwurf hatte noch „30 m“). Die Pfeillänge im Bild
  ist der Versatz im Maßstab des Bildes und zeigt so „wenig“ oder „deutlich“.
- **Keine Empfehlung („Zentriert“)**, wenn der Unterschied zwischen stärkstem und
  schwächstem Steigen im Kreis klein ist oder der Versatz klein gegen den Kreisradius ist.
  Startwerte: 0,5 m/s und 15 % des Radius (Festlegung Claude, Feinwerte Builder).
- **Gar nichts** (kein Pfeil, kein „Zentriert“), solange kein ganzer Kreis vorliegt oder im
  Kreis eine GPS-Lücke von mehr als 3 s liegt. Das Bild zeigt dann nur die vorhandenen
  Punkte.

### Die Assistenzzeile

Rangfolge neu (fett = neu), sonst wie bisher:

1. fehlende Berechtigung (mit „Einstellungen“)
2. unterbrochene Aufzeichnung (mit „OK“)
3. Hinweis „Standort nur beim Verwenden“
4. **Solange gekreist wird:** „Verlagern“ mit Pfeil (relativ zur selben Flugrichtung wie
   im Bild), oder „Zentriert · Ø +1,4“ (mittleres Steigen des letzten Kreises), oder leer.
   In der Haltezeit nach dem Kreisen gilt dieser Rang nicht mehr; dann kommen 5 und 6
   durch.
5. **Zurück zum Bart:** „Bart +1,8 · 240 m“ mit Pfeil relativ zum Kurs über Grund (wie
   beim Landepunkt)
6. Landepunkt
7. leer

### Bärte merken und „Zurück zum Bart“

- Ein Bart entsteht, wenn ein ganzer Kreis im Mittel mindestens 0,5 m/s steigt (Festlegung
  Claude). Weitere Kreise kurz danach gehören zum selben Bart (dieselbe Regel wie beim Wind:
  nach mehr als 120 s Pause ein neuer).
- Gemerkt werden: Ort (Steig-Schwerpunkt des letzten steigenden Kreises), Höhe dort,
  mittleres Steigen über den ganzen Bart (Höhengewinn durch Zeit), Zeit des letzten
  Kreises.
- Nach dem Verlassen wandert der gemerkte Ort mit dem geschätzten Wind weiter.
- „Zurück zum Bart“ zeigt den zuletzt gekreisten Bart, sobald das Kreisen beendet ist
  (also schon in der Haltezeit des Bildes), und bis die eingestellte Zeit seit dem letzten Kreis darin um ist (Vorgabe 5 min; „Aus“
  schaltet die Zeile ab). Unter 50 m Entfernung wird nichts gezeigt (man ist da).
- Die Bärte gelten für einen Flug. Ein neuer Start beginnt leer. Sie werden nicht
  gespeichert und überleben keinen Neustart der App (Festlegung Claude).

### Karte

- Jeder Bart des laufenden Flugs ist ein Punkt mit seinem mittleren Steigen als Zahl
  („+1,8“), am mit dem Wind versetzten Ort.
- Punkte verblassen mit dem Alter und verschwinden nach 30 Minuten (Festlegung Claude,
  nicht einstellbar).
- Sie sind unabhängig vom Knopf „Thermik“ (der schaltet die kk7-Kacheln) und erscheinen,
  wenn der Assistent eingeschaltet ist.

### Einstellungen

Neue Zeile „Thermikassistent“ in der Übersicht der Einstellungen (in der Gruppe mit
„Vario“ und „Start und Landung“, nicht bei der Karte), mit eigener Unterseite:

| Einstellung | Werte | Vorgabe |
|---|---|---|
| Thermikassistent | Ein / Aus | Ein |
| Kreisansicht bleibt | 10 / 20 / 30 / 60 s | 20 s |
| Zurück zum Bart | Aus / 2 / 5 / 10 min | 5 min |

Aus schaltet Kreisbild, Assistenzzeile und Kartenpunkte ab; die Windschätzung bleibt
unberührt. Die Zeile der Übersicht zeigt „Ein“ oder „Aus“. Welche Schwellen einstellbar
sind, ist Festlegung Claude nach dem Wunsch des Nutzers („wie lange die Kreisansicht
bleiben soll etc.“); die Erkennungsschwellen selbst (270°, 8 s, 0,5 m/s, 15 %) sind nicht
einstellbar.

## Ansätze

**Berechnung der Empfehlung**, drei Wege betrachtet:

1. **Bester Punkt des letzten Kreises:** Pfeil zur Stelle mit dem höchsten Steigwert.
   Einfach, aber ein einzelner Messwert entscheidet; springt bei jeder Böe.
2. **Steig-Schwerpunkt des letzten Kreises (gewählt):** alle Punkte zählen mit ihrem
   Steigen; gibt Richtung und Entfernung, ist ruhig, gut mit synthetischen Flügen prüfbar
   und passt zur Punktgröße im Bild.
3. **Bart-Modell anpassen** (Ort, Stärke, Breite aus den Messwerten schätzen): auf dem
   Papier am genauesten, mit einem Punkt pro Sekunde vom Handy-GPS aber unzuverlässig und
   schwer nachvollziehbar, wenn es falsch liegt.

Der Nutzer hat die Wahl des Rechenwegs Claude überlassen; gewählt ist Weg 2.

**Anzeige**, drei Entwürfe im Browser gezeigt (A: nur Pfeil in der Assistenzzeile; B:
Kreisbild statt Kacheln; C: Kreisbild über den ganzen Schirm). Der Nutzer hat **B**
gewählt, mit größerem Kreis. A fiel weg, weil ein beim Kreisen mitdrehender Pfeil schwer zu
lesen ist; C, weil der große Steigwert fehlt.

**Wo gerechnet wird:** wie bei Gleitzahl und Wind in Rust. Ein neues reines Modul in
`flight-core`, aufgerufen von `vario-engine` (`Processor`, je GPS-Fix), Ergebnis als neues
Feld in `Status`; die Oberfläche zeichnet nur (SVG, Drehung auf Flugrichtung in
`logic.js`, dort testbar). Rechnen in JavaScript scheidet aus denselben Gründen aus wie
damals.

## Rahmen

- Architektur und Regeln wie in `apps/sky/CLAUDE.md`; keine neuen Abhängigkeiten.
- Was es schon gibt: `flight_core::wind::WindEstimator` erkennt Kreise aus Kurs und Tempo
  (Drehrate ≥ 4°/s, Lücke ≤ 3 s, neuer Bart nach 120 s) und liefert den Wind;
  `Processor::update_glide_and_wind` füttert ihn je Fix; der Steigwert kommt aus
  `VarioFilter::reading()`; die Flugphase aus `FlightPhaseDetector`.
- Die Assistenzzeile ist `SkyLogic.assistLine` in `apps/sky/ui/logic.js` (mit Tests in
  `ui/tests/logic.test.js`), 56 px hoch; die Höhe bleibt.
- Die Oberfläche fragt `status` alle 200 ms ab. Das Kreisbild hat höchstens 60 Punkte, das
  passt in `Status`.
- Die Kacheln heute: Höhe, km/h, Kurs, Gleitzahl, Wind (`.tiles` in `ui/index.html`).
- Der Simulator (`sensor-sim`, `Segment::circling`) kennt nur gleichmäßiges Steigen im
  Kreis. Für Tests braucht er einen Bart als Feld: Steigen abhängig vom Abstand zu einem
  Kern, der mit dem Wind zieht, so dass ein versetzter Kreis auf einer Seite stärker
  steigt.
- Tests mit bekannter Wahrheit (geprüft wird die Richtung, nicht eine Entfernung): Kreis
  neben dem Kern → Empfehlung zeigt zum Kern; Kreis um den Kern → „Zentriert“; mit Wind und
  Versatz bleibt die Empfehlung richtig; einige Sekunden Aufrichten und Weiterkreisen →
  Bild und Kreisen bleiben; GPS-Lücke → keine Empfehlung; am Boden nichts.
- Der Desktop-Selbsttest (`smoke.rs`) spielt einen solchen Flug ab und prüft, dass das
  Kreisbild erscheint, ein Pfeil steht und die Kacheln zurückkommen.
- Dokumentation: neuer Abschnitt in `docs/ALGORITHMEN.md`, Stand in `apps/sky/CLAUDE.md`.
- Klar benennen, was nur im Simulator geprüft ist.
- Arbeit auf dem Zweig `feature/sky-thermikassistent` (von `main`), getrennt von
  `feature/trail-android`; größere Arbeit geht als PR.

## Dem Builder überlassen

- Ob Teile der Kreiserkennung aus `wind.rs` geteilt werden; der Assistent braucht seinen
  eigenen, nachsichtigeren Zustand, und die Windschätzung behält ihr Verhalten.
- Größe des Vario-Verzugs und genaue Schwellen (Unterschied im Steigen, Anteil am Radius, Pause von 8 s, Mindeststeigen
  eines Barts, Dämpfung des Maßstabs), jeweils mit Simulator-Test belegt.
- Abbildung von Steigen auf Punktgröße (mit Ober- und Untergrenze) und genaue Gestaltung
  von Punkten, Pfeil und Dreieck im bestehenden Stil.
- Form der neuen Felder in `Status` und wie die Bärte zur Karte kommen.
- Wo die drei Einstellungen gespeichert werden (eigene Struktur wie `WarningSettings` oder
  in `VarioSettings`); alte Einstellungsdateien müssen weiter laden.
- Höchstzahl gemerkter Bärte je Flug.
- Genaue Gestaltung der Kartenpunkte und ihres Verblassens.
