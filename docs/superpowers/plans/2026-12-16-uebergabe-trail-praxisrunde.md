# Übergabe Trail: Verbesserungen aus der Praxis, an den Mac

Stand: 2026-12-17 · Branch `feature/trail-praxisrunde` (mit `main` ab `58a3f1c`, also mit dem Weckruf) ·
Plan `docs/superpowers/plans/2026-12-16-trail-praxisrunde.md` · Entwurf
`docs/superpowers/specs/2026-12-16-trail-praxisrunde-design.md`

**Reihenfolge:** Der Weckruf ist getestet und in `main`, `main` ist in diesem Branch. Jetzt folgen
Mac-Bau und Gerätetest, erst danach der Merge.

**Wichtig: Der Swift-Code wurde unter Linux geschrieben und nie gebaut.** Kein XCTest und kein
UI-Test lief, keine Seite wurde angesehen. Übersetzungsfehler beheben und jede Korrektur notieren
(Datei, Zeile, was geändert wurde).

**Der Kern und seine Schnittstelle zu Swift haben sich geändert.** Deshalb zuerst
`apps/trail/scripts/build-core.sh`, dann `apps/trail/scripts/test.sh`.

Datenbank, Abgleich und Server bleiben gleich: kein neues Schema, kein Ausrollen des Servers. Base
und Sky müssen nicht neu gebaut werden.

## Geprüft unter Linux

| Prüfung | Ergebnis |
|---|---|
| `cargo test --workspace` | 3051 bestanden, 0 gescheitert, 4 übersprungen |
| `cargo clippy --workspace --all-targets -- -D warnings` | ohne Befund |
| `cargo fmt --check` | ohne Befund |
| `swiftc -parse` über alle Swift-Dateien von Trail | ohne Ausgabe |

| `WakeControllerTests` gegen Attrappen | 30 bestanden |

Alle Prüfungen liefen am 2026-12-17 auf dem Stand mit `main` und dem Nachholen der Abmeldung. `swiftc
-parse` findet Syntaxfehler, aber keine Typfehler und keine falschen Namen. Jede Aufgabe und der
ganze Branch wurden außerdem gegen die echten Definitionen gelesen. Das ist keine Übersetzung.

## Was neu ist

- **Wegpunkte setzen** ist ein runder Knopf am rechten Kartenrand (`waypoint-toggle`), nach jedem
  Start aus. Die Leiste „Wegpunkte | Abschnitte“ ist weg. Verschieben geht nur, wenn er an ist.
- **„Hier starten“** an jeder Ortskarte; mit vorhandener Route „Neue Route ab hier“, das beim
  Führen fehlt.
- **Ganz hochgezogenes Blatt:** ohne die beiden Zeilen über den Reitern; beim Führen steht dort die
  Führung, mit den restlichen Höhenmetern (auch auf der Karte).
- **Halbes Blatt:** Seite „Route“ immer, oben die Regler für Relief (Dunkel) und Hangneigung
  (Winter), darunter die zugeklappte Zeile „Wegewahl“.
- **Optionen:** „Darstellung“ statt „Kartendarstellung“; neue Seite „Wegewahl“ mit Voreinstellungen
  je Sportart, nur auf diesem iPhone.
- **Fotos** einer Tour auswählen und löschen, einzeln auch in der Vollansicht.
- **Tourdaten** in zusammengefassten Zeilen, mit Durchschnitts- und Höchsttempo.
- **Name beim Speichern** einer Aufnahme änderbar.
- **Packen:** „Packlisten“ als eigene Seite, alle drei Zeilen mit Zahl.
- **Abmelden ohne Netz** (Befund aus Schritt 26 des Weckrufs): Trail merkt sich, dass der Server
  davon noch nichts weiß, und holt es nach, sobald Trail wieder nach vorn kommt und ihn erreicht.
  Dasselbe gilt für den ausgeschalteten Schalter „Mitteilungen bei neuen Nachrichten“. Bis dahin
  liegt der alte Zugang noch auf dem iPhone, höchstens 90 Tage, und dient nur diesem Abmelden.

**An der Schnittstelle:** `GuidanceInfo.ascentLeftM` (nach `toDestinationS`),
`TrackView.avgMovingSpeedMps` und `maxSpeedMps` (nach `maxEleM`), `accountFinishSignOuts()`.

## Schritte auf dem Mac

1. Branch holen: `git fetch`, `git checkout feature/trail-praxisrunde`, `git pull`.
2. `apps/trail/scripts/build-core.sh`
3. `(cd apps/trail && xcodegen generate)`
4. Erst die Unit-Tests: `apps/trail/scripts/test.sh -only-testing:ZeroGridTrailTests`
5. Dann alles: `apps/trail/scripts/test.sh`
6. Als Update auf das iPhone installieren, die vorhandene App nicht löschen.

## Worauf zu achten ist

- **`Pack/PackTab.swift`, `PackPresenter`:** Beim Wechsel Packlisten → Liste → Packlisten öffnet
  ein Blatt erst, wenn das vorige weg ist (`onDismiss`). Bleibt eine Seite aus, hier zuerst suchen.
- **`PackUITests`, `endingWith: ", 1"`:** Der Test nimmt an, dass SwiftUI die Zeile als „Name, Zahl“
  vorliest.
- **`GuideUITests.testArrivalInTheRaisedSheet`:** nimmt an, dass die berechnete Route dem
  aufgezeichneten Gang folgt und die Ankunft auslöst.
- **`PlanUITests.testStartHereWithThePositionKnown`:** nimmt den Standort aus der Wiedergabe an und
  den Finger bei (0,5, 0,45).
- **`MediaEditUITests.testDeleteSeveralPhotos`:** „Auswählen“ muss nach dem Einfügen im Bild sein.
- **`RecordingUITests`, `clearAndType`:** löscht das Feld mit der Löschtaste; hängt davon ab, wo der
  Tipp die Einfügemarke setzt.

## Prüfliste für das iPhone

1. Zehnmal auf die Karte tippen: kein Wegpunkt. Knopf an: jeder Tipp setzt einen. App neu starten:
   aus.
2. Knopf aus, mit dem Finger auf einem Wegpunkt beginnen und wischen: Die Karte bewegt sich, der
   Wegpunkt bleibt. Tipp darauf: Menü.
3. Finger auf die Karte halten, „Hier starten“, weitertippen. Während des Führens fehlt „Neue Route
   ab hier“.
4. Mit Führung ganz hochziehen: Abbiegehinweis, Reststrecke, Höhenmeter; ohne Führung nur die
   Reiter. Sieht die Führung im Blatt ordentlich aus?
5. Aufnahme ohne Route, halbes Blatt: „Unterwegs“ und „Route“. Relief bei Dunkel, Hangneigung bei
   Winter: Lassen sich die Regler ziehen, ohne dass sich das Blatt bewegt?
6. Voreinstellung für eine Sportart ändern: Eine neue Route nutzt sie, eine gespeicherte alte bleibt
   gleich.
7. Drei Fotos löschen (Testfotos), auf dem zweiten Gerät nachsehen; in der Mediathek sind sie noch
   da. Dabei einmal eine Sprachnotiz laufen lassen: „Stopp“ bleibt erreichbar.
8. Aufnahme beenden, Namen ändern, speichern, auch mit halbem Blatt: Die Tastatur verdeckt nichts,
   der Name steht in „Touren“.
9. Tourdaten: drei zusammengefasste Zeilen, Tempi plausibel.
10. „Packen“: drei Zeilen mit Zahl; aus einer Liste zurück zu „Packlisten“; aus einer Liste an einer
    Route zurück zu „Routen“.
11. Eine Packliste aus „Packlisten“ öffnen, sich vom zweiten Konto schreiben lassen und auf die
    Mitteilung tippen: Das Gespräch öffnet sich, „Packlisten“ drängt sich nicht davor.
12. Vier Knöpfe am Kartenrand verdecken bei halbem Blatt nichts Wichtiges, auch mit offener
    Ortskarte.
13. **Abmelden ohne Netz, nur im Simulator mit `kim`, nie mit dem eigenen Konto.** `kim` hat
    Mitteilungen erlaubt. WLAN des Macs aus, unter **Konto** „Abmelden“ → „Behalten“. WLAN wieder
    an, Trail im Simulator schließen und neu öffnen, zehn Sekunden warten, wieder schließen. Vom
    iPhone an `kim` schreiben: Im Simulator kommt **nichts**, auch nicht „Neue Nachricht“. Danach
    `kim` mit Passwort neu anmelden, noch einmal schreiben: Die Mitteilung kommt mit Namen und Text.
14. **Schalter ohne Netz aus, wieder im Simulator mit `kim`.** WLAN des Macs aus, den Schalter unter
    **Konto** ausschalten, WLAN an, Trail schließen und neu öffnen, zehn Sekunden warten, schließen.
    Vom iPhone schreiben: Im Simulator kommt nichts. Schalter wieder an: Die nächste Nachricht kommt
    mit Mitteilung.
15. **Noch offen vom Weckruf (Schritt 28), unterwegs:** Mit Führung die Route verlassen. Hinweise und
    Ansagen kommen wie früher, auch wenn zwischendurch eine Nachricht eintrifft.
