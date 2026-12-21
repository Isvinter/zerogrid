# Energieverbrauch, Meilenstein 4: Packlistengewicht im Speichern-Dialog (kurzer Entwurf)

Stand 2026-12-21, mit dem Nutzer abgestimmt. Ergänzt den Abschnitt „Packliste (Meilenstein 4)“ in
`2026-12-20-energieverbrauch-design.md` und ersetzt dessen Vorschlag (zweite Zahl an der Tour).

## Warum

Wer mit einer Route samt Packliste unterwegs ist, soll das Rucksackgewicht nicht von Hand
nachschlagen und zum übrigen Zusatzgewicht addieren müssen (Beispiel des Nutzers: 26,3 kg Packliste
+ 14,8 kg Zusatzgewicht). Die Energie soll trotzdem mit der vollen Last rechnen.

## Ziele

- Ist beim Beenden einer Aufzeichnung in Trail eine gespeicherte Route geladen, zeigt der Dialog
  „Track speichern?“ das Rucksackgewicht ihrer Packliste als eigene Zeile.
- Ins Feld „Zusatzgewicht“ kommt nur, was nicht in der Liste steht. Die App rechnet die Summe aus
  und speichert sie als Zusatzgewicht der Tour.

## Nicht-Ziele

- Kein neues Feld in der Datenbank, keine Änderung am Abgleich, am Server, an Base oder am Paket
  von Trail an Base. Die Tour kennt nur die Summe.
- Keine Aufteilung beim späteren Ändern an der Tour (Trail-Tourseite, Base): dort steht wie heute
  eine Zahl.
- Kein Bezug auf die Packliste beim Import oder in Base (Base zeichnet nicht auf).
- Android: kommt mit Meilenstein 5.

## Ansätze

- **A, zweite Zahl an der Tour** (Vorschlag im ersten Entwurf): Packlistengewicht getrennt
  gespeichert und abgeglichen. Herkunft bleibt sichtbar, kostet Schema-, Abgleich-, Base- und
  Paketänderungen. Verworfen.
- **B, Feld vorbelegen, Summe im Dialog** (vom Nutzer gewählt 2026-12-21): nur Trail-Oberfläche,
  gespeichert wird eine Zahl. Gewählt, weil es unkompliziert und alltagstauglich bleibt und klein ist.

## Was gezeigt wird

```
Track speichern?
Name            [ Herzogstand 21.12. ]

Packliste „Herzogstand“        26,3 kg  [✓]
  2 Teile ohne Gewicht
Zusatzgewicht            [ 14,8 ] kg
  zusätzlich zur Packliste
─────────────────────────────────────
Zusammen                       41,1 kg
```

## Vom Nutzer entschieden (2026-12-21)

- Es zählt die **ganze Liste**, nicht nur die abgehakten Teile.
- Das Gewicht ist das **Rucksackgewicht ohne „am Körper“** (`pack_g` der Liste).
- Die Packlistenzeile ist **nicht änderbar**; ein **Haken** nimmt sie aus der Summe (Standard: an).
- Das Feld „Zusatzgewicht“ nimmt nur den Teil außerhalb der Liste; vorbelegt wie heute mit dem
  letzten Wert dieser Sportart. **Gemerkt wird nur der eingetippte Teil**, nie die Summe (sonst
  zählt die Liste beim nächsten Mal doppelt).
- „Zusammen“ läuft beim Tippen mit; gespeichert wird die Summe über den bestehenden Aufruf
  `setTrackExtraLoad`.
- Maßgeblich ist die Route, die **beim Beenden der Aufzeichnung** geladen ist.
- Ohne geladene gespeicherte Route oder ohne Packliste sieht der Dialog aus wie heute.
- Keine Datenbank- oder Abgleichsänderung.

## Umsetzung (Stand des Codes)

- Der Kern hat schon alles: `loadedRouteId()` und `packList(route:)` (rechnet die Liste aus, auch
  wenn sie nie geöffnet wurde, und schreibt beim bloßen Lesen nichts). `PackListInfo` trägt
  `weight` mit `packG` und `missing`. Kein Kern- und kein FFI-Umbau zu erwarten.
- Trail: `RecordingController` liest beim Beenden (dort, wo heute `askForLoad` läuft) einmal die
  Packliste der geladenen Route, im Hintergrund wie die übrigen Kernaufrufe; `save(name:load:)`
  addiert. `LoadPresets` merkt den eingetippten Teil. Neue Zeile im Dialog neben `LoadField`.
- Obergrenze: die **Summe** muss wie heute höchstens 100 kg sein; sonst steht der bekannte
  Hinweis unter „Zusammen“ und nichts wird gespeichert.

## Entscheidungen von Claude, zum Gegenlesen

1. Die Zeile erscheint, sobald die Liste der geladenen Route Gegenstände hat, auch wenn sie nie
   geöffnet wurde. Hat sie keine (z. B. keine Module), keine Zeile.
2. Haben alle Teile kein Gewicht (`packG` = 0), steht „0 kg“ mit dem Hinweis auf fehlende
   Gewichte; die Zeile bleibt, damit klar ist, warum nichts dazukommt.
3. Der Haken wird nicht gemerkt; jeder Dialog beginnt mit „an“.
4. Untertitel des Felds mit Packliste: „zusätzlich zur Packliste“ statt „Rucksack, Taschen,
   Einkauf“.
5. Gespeichert werden Gramm: `packG` + eingetippter Teil, ohne Zwischenrundung; angezeigt mit einer
   Nachkommastelle.
6. Ist die Liste nicht lesbar (Fehler des Kerns), keine Zeile; der Dialog funktioniert wie heute.
7. Fragt der Dialog nicht nach Last (Sportart ohne Modell, `asksLoad` falsch), auch keine
   Packlistenzeile.

## Dem Bauenden überlassen

- Genaue Anordnung, Barrierefreiheit (VoiceOver-Texte), Bezeichner für UI-Tests.
- Ob die Summe als eigener kleiner Typ testbar gemacht wird (empfohlen: reine Funktion mit
  Swift-Unittests).

## Prüfung

Linux: Swift-Unittests für die Summe und das Merken; Mac: Bau, Tests, UI-Test des Dialogs mit
Packliste; iPhone: kurze Prüfliste (mit Route + Liste aufzeichnen, Haken aus, nur Zusatzgewicht,
über 100 kg, ohne Route).
