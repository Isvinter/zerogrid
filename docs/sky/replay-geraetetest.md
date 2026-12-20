# Gerätetest: 3D-Replay in Sky

Für das iPhone 13 Pro Max, mit einem echten Flug. Am Desktop (Linux, WebKitGTK) ist das Replay
durch den Selbsttest geprüft (`VARIO_SMOKE_REPLAY`, siehe `apps/sky/CLAUDE.md`); echte Finger,
iOS-WebKit, Akku und Wärme gibt es nur am Gerät. Was im Replay zu sehen sein soll, steht in
[docs/SKY.md](../SKY.md#3d-replay).

## Vorbereitung

1. Der Branch `feature/flug-replay-3d-sky` muss auf GitHub sein, sonst findet ihn der Mac nicht;
   wann er hochgeladen wird, entscheidest du (Claude fragt vorher). Dann auf dem Mac den Branch
   holen und Sky für das iPhone bauen und installieren, wie in [ios-test.md](ios-test.md),
   Abschnitt 3 „Bauen und installieren“. Im Terminal des Macs, im Ordner des Repositorys:

   ```sh
   git fetch origin
   git switch feature/flug-replay-3d-sky
   cd apps/sky/src-tauri
   cargo tauri ios build --debug --target aarch64 --ci
   xcrun devicectl device install app --device <UDID> "gen/apple/build/arm64/ZeroGrid Sky.ipa"
   ```

   `<UDID>` ist die Kennung des iPhones (`xcrun devicectl list devices`).
2. Auf dem iPhone ist eine Region installiert, unter der ein echter Flug liegt (z. B.
   Isarwinkel/Achensee), und dieser Flug steht unter „Flüge“.
3. Für Punkt 15 einen Flug bereithalten, der außerhalb aller installierten Regionen liegt (oder die
   Region dafür kurz ausblenden: „Einstellungen → Karten und Darstellung“, Region antippen,
   „Ausblenden“; danach wieder einblenden).

## Prüfpunkte

Jeden Punkt abhaken oder notieren, was stattdessen geschah.

1. [ ] „Flüge“ → Flug antippen → „Ansehen“: Die Karte zeigt den Flug, im Kasten mit dem Flug steht
   „3D“.
2. [ ] „3D“ antippen: Nach höchstens etwa 2 s ist die Karte gekippt und der Schirm in der Mitte;
   unten steht die Leiste, der Kasten mit dem Flug ist weg.
3. [ ] Berge und Täler sind als Relief zu sehen (nicht flach).
4. [ ] Die Linie des Flugs auf dem Boden ist dünn und halb durchsichtig, in ihrer Farbe von der
   Karte; die Linie in der Luft ist deutlich kräftiger.
5. [ ] Bei 10× „Abspielen“: Es läuft flüssig. Gefühl notieren: ______
6. [ ] Tempo auf 120× tippen: Es läuft flüssig. Ruckelt es bei einem Tempo, notieren bei welchem:
   ______
7. [ ] Während es läuft, mit einem Finger die Karte verschieben: Die Kamera springt auf „Frei“, der
   Schirm fliegt durchs Bild.
8. [ ] „Verfolgen“ antippen: Der Schirm ist sofort wieder in der Mitte, mit dem Zoom von vorher.
9. [ ] Bei „Verfolgen“ mit zwei Fingern zoomen (auseinander und zusammen): Der Schirm bleibt in der
   Mitte, die Kamera bleibt auf „Verfolgen“.
10. [ ] Bei „Verfolgen“ mit zwei Fingern drehen: Der Schirm bleibt in der Mitte, die Kamera bleibt
    auf „Verfolgen“.
11. [ ] Bei „Verfolgen“ mit zwei Fingern gemeinsam nach oben oder unten wischen (kippen): Die Neigung
    ändert sich, der Schirm bleibt in der Mitte.
12. [ ] Den Schieber mit dem Daumen ziehen: Der Schirm springt mit, die Werte unter der Leiste
    (Uhrzeit, Höhe, „ca. … ü. G.“, Steigen, Tempo) ändern sich. Die Leiste liegt über dem
    Kartenhinweis und nicht unter dem Home-Balken.
13. [ ] Während es läuft, das iPhone sperren, nach etwa 10 s entsperren: Das Replay steht angehalten
    an der Stelle von vorher (es ist nicht weitergesprungen).
14. [ ] „Einstellungen → Karten und Darstellung“ auf „Dunkel“, zurück zur Karte, „3D“: Der Himmel ist
    dunkel, die Leiste dunkel und lesbar. Danach wieder auf „Hell“, wenn gewünscht.
15. [ ] Den Flug außerhalb der Regionen (siehe Vorbereitung 3) ansehen und „3D“ antippen: Statt des
    Titels steht kurz „Hier sind keine Höhendaten installiert“; keine leere Karte, keine Meldung.
16. [ ] Replay mit × schließen: Die Karte ist flach, nach Norden ausgerichtet und zeigt den Flug wie
    vor dem Öffnen; der Kasten mit dem Flug ist wieder da.
17. [ ] Kasten mit dem Flug schließen: Der eigene Standort ist zu sehen, „Folgen“ führt zu ihm und
    folgt ihm wie vorher.
18. [ ] Replay noch einmal öffnen, dann auf „Instrumente“ „Start“ drücken: Das Vario läuft normal
    (Ton, Werte), die Karte zeigt den eigenen Standort, kein Replay. „3D“ bei einem gezeigten Flug
    sagt jetzt „Während der Aufzeichnung nicht möglich“. Danach „Stopp“.
19. [ ] Nur notieren: Wärme und Akkustand nach etwa 5 Minuten Replay am Stück (Akku in % vorher und
    nachher): ______

## Ergebnis

Was nicht wie beschrieben war, mit der Nummer des Punkts an Claude geben; ein Bildschirmfoto hilft
bei allem, was falsch aussieht.
