# Gerätetest: 3D-Replay in Sky

Für das iPhone 13 Pro Max, mit einem echten Flug. Am Desktop (Linux, WebKitGTK) ist das Replay
durch den Selbsttest geprüft (`VARIO_SMOKE_REPLAY`, siehe `apps/sky/CLAUDE.md`); echte Finger,
iOS-WebKit, Akku und Wärme gibt es nur am Gerät. Was im Replay zu sehen sein soll, steht in
[docs/SKY.md](../SKY.md#3d-replay).

## Vorbereitung

1. Der Branch `feature/flug-replay-3d-sky` muss auf GitHub sein, sonst findet ihn der Mac nicht;
   wann er hochgeladen wird, entscheidest du (Claude fragt vorher). Dann auf dem Mac den Branch
   holen und Sky für das iPhone bauen und installieren, wie in [ios-test.md](ios-test.md),
   Abschnitt 3 „Bauen und installieren“:

   a) Das iPhone per Kabel an den Mac anschließen und entsperren.

   b) Im Terminal des Macs diese Zeilen nacheinander eingeben. `<Ordner des Repositorys>` ist ein
   Platzhalter: Dort gehört der Pfad des Ordners `zerogrid` auf dem Mac hin. Wenn du ihn nicht
   weißt: `cd` und ein Leerzeichen tippen, dann den Ordner `zerogrid` aus dem Finder ins
   Terminal-Fenster ziehen; der Pfad wird dann eingefügt.

   ```sh
   cd <Ordner des Repositorys>
   git fetch origin
   git switch feature/flug-replay-3d-sky
   git pull
   cd apps/sky/src-tauri
   cargo tauri ios build --debug --target aarch64 --ci
   xcrun devicectl device install app --device <UDID> "gen/apple/build/arm64/ZeroGrid Sky.ipa"
   ```

   `<UDID>` ist die Kennung des iPhones: `xcrun devicectl list devices` zeigt sie.
2. Auf dem iPhone ist eine Region installiert, unter der ein echter Flug liegt (z. B.
   Isarwinkel/Achensee), und dieser Flug steht unter „Flüge“. Im Folgenden heißt er „der Flug“.
3. Für Punkt 17 einen zweiten Flug bereithalten, der außerhalb aller installierten Regionen
   liegt. Gibt es keinen, geht Punkt 17 auch mit dem Flug: Dort steht, wie du dafür die Region
   kurz ausblendest.
4. Sky öffnen, auf „Instrumente“ „Start“ drücken, unten auf „Karte“ wechseln und warten, bis
   dein Standort als Punkt erscheint (am Fenster oder draußen geht das schneller). Dann auf
   „Instrumente“ „Stopp“ drücken. So kennt die Karte deinen Standort (für Punkt 19). Wird Sky
   zwischendurch beendet, diesen Schritt wiederholen. Entsteht dabei (oder bei Punkt 20) ein
   kurzer Eintrag unter „Flüge“, kannst du ihn nach dem Test löschen.

## Prüfpunkte

Jeden Punkt abhaken oder notieren, was stattdessen geschah. „Den Flug in 3D öffnen“ heißt
immer: unten auf „Flüge“, den Flug antippen, „Ansehen“, dann im Kasten mit dem Flug auf der
Karte „3D“ antippen.

1. [ ] „Flüge“ → den Flug antippen → „Ansehen“: Die Karte zeigt den Flug, im Kasten mit dem Flug
   steht „3D“.
2. „3D“ antippen. Nach höchstens etwa 2 s:
   - [ ] a) Die Karte ist gekippt, der Schirm steht in der Mitte.
   - [ ] b) Unten steht die Leiste mit „Abspielen“, Tempo, Schieber, „Verfolgen“/„Frei“ und ×.
   - [ ] c) Der Kasten mit dem Flug ist weg.
3. [ ] Berge und Täler sind als Relief zu sehen (nicht flach).
4. [ ] Die Linie des Flugs auf dem Boden ist dünn und halb durchsichtig, in ihrer Farbe von der
   Karte; die Linie in der Luft ist deutlich kräftiger.
5. [ ] Bei 10× „Abspielen“ antippen: Es läuft flüssig. Gefühl notieren: ______
6. [ ] Auf das Tempo tippen, bis 120× dasteht: Es läuft flüssig. Ruckelt es bei einem Tempo,
   notieren bei welchem: ______
7. [ ] Das Tempo wieder auf 10× stellen. Steht das Replay (am Ende des Flugs hält es an),
   „Abspielen“ antippen. Während es läuft, mit einem Finger die Karte verschieben: Die Kamera
   springt auf „Frei“, der Schirm fliegt durchs Bild.
8. [ ] „Verfolgen“ antippen: Der Schirm ist sofort wieder in der Mitte, mit dem Zoom, den du
   zuletzt hattest.
9. [ ] Bei „Verfolgen“ mit zwei Fingern zoomen (auseinander und zusammen): Der Schirm bleibt in der
   Mitte, die Kamera bleibt auf „Verfolgen“.
10. [ ] Bei „Verfolgen“ mit zwei Fingern drehen: Der Schirm bleibt in der Mitte, die Kamera bleibt
    auf „Verfolgen“.
11. [ ] Bei „Verfolgen“ mit zwei Fingern gemeinsam nach oben oder unten wischen (kippen): Die Neigung
    ändert sich, der Schirm bleibt in der Mitte.
12. [ ] Den Schieber mit dem Daumen ziehen: Der Schirm springt mit, die Werte unter der Leiste
    (Uhrzeit, Höhe, „ca. … ü. G.“, Steigen, Tempo) ändern sich.
13. [ ] Wo die Leiste liegt: über der kleinen Schrift der Karte mit „©“ (die verdeckt sie nicht),
    und nicht unter dem Balken am unteren Rand des iPhones (zum Wechseln der Apps).
14. [ ] Den Schieber etwa in die Mitte ziehen und „Abspielen“ antippen. Während es läuft, das
    iPhone sperren, nach etwa 10 s entsperren: Das Replay steht angehalten
    an der Stelle von vorher (es ist nicht weitergesprungen).
15. Unten auf „Einstellungen“, dann „Karten und Darstellung“, dort „Dunkel“ wählen. Das schließt
    das Replay. Zurück auf „Karte“ und im Kasten mit dem Flug „3D“ antippen:
    - [ ] a) Der Himmel über den Bergen ist dunkel.
    - [ ] b) Die Leiste ist dunkel, ihre Schrift lesbar.
16. [ ] „Einstellungen“ → „Karten und Darstellung“ → „Hell“ (oder „Dunkel“ lassen, wenn du die
    Karte lieber so hast), dann zurück auf „Karte“: Kein Replay ist mehr offen, die Karte ist
    flach.
17. [ ] Den zweiten Flug aus Vorbereitung 3 ansehen („Flüge“ → Flug → „Ansehen“) und „3D“ antippen:
    Statt des Titels steht kurz „Hier sind keine Höhendaten installiert“; keine leere Karte,
    keine Meldung.
    Ohne zweiten Flug: „Einstellungen“ → „Karten und Darstellung“, die Region antippen,
    „Ausblenden“; dann den Flug ansehen und „3D“ antippen wie eben. Danach die Region auf
    demselben Weg wieder „Einblenden“.
18. Den Flug in 3D öffnen (siehe oben), dann das Replay mit × schließen:
    - [ ] a) Die Karte ist flach, nach Norden ausgerichtet und zeigt den Flug wie vor dem Öffnen.
    - [ ] b) Der Kasten mit dem Flug ist wieder da.
19. Im Kasten mit dem Flug „Schließen“ antippen:
    - [ ] a) Der eigene Standort ist als Punkt zu sehen (nur, wenn Vorbereitung 4 seit dem
      letzten Start von Sky gemacht ist; sonst kennt die Karte ihn nicht).
    - [ ] b) „Folgen“ antippen: Die Karte springt zum eigenen Standort.
20. Den Flug in 3D öffnen (siehe oben), dann unten auf „Instrumente“ wechseln und „Start“ drücken:
    - [ ] a) Das Vario läuft: Auf dem Knopf steht „Stopp“, die Werte ändern sich.
    - [ ] b) Unten auf „Karte“: Kein Replay ist offen (keine Leiste, die Karte ist flach), der
      eigene Standort ist zu sehen.
21. [ ] Während das Vario noch läuft: „Flüge“ → den Flug antippen → „Ansehen“, dann „3D“
    antippen: Statt des Titels steht kurz „Während der Aufzeichnung nicht möglich“, die Karte
    bleibt flach. Danach auf „Instrumente“ „Stopp“ drücken.
22. [ ] Nur notieren: Den Flug in 3D öffnen (siehe oben), Akkustand in % notieren, etwa 5 Minuten
    bei 1× abspielen (ist der Flug kürzer, am Ende noch einmal „Abspielen“), dann Wärme des iPhones und Akkustand notieren: vorher ___ %, nachher ___ %,
    Wärme: ______

## Ergebnis

Was nicht wie beschrieben war, mit der Nummer des Punkts (und dem Buchstaben) an Claude geben; ein
Bildschirmfoto hilft bei allem, was falsch aussieht.
