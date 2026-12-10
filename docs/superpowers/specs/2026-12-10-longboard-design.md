# Longboard als Sportart

Stand: 2026-12-10 · vom Nutzer freigegeben (kleine Änderung)

## Worum es geht

Der Nutzer fährt im Alltag Longboard (LDP, Pantheon Supersonic): zum Fitbleiben und für Wege bis
4–5 km. Alle Touren, die bisher als „Rad“ gespeichert sind, waren Longboard-Fahrten; es gibt die
Sportart nur nicht. Sie kommt jetzt dazu, mit einem eigenen Routenprofil. Die folgende
Nutzerstatistik (je Sportart, Rekorde) braucht die richtige Sportart an den Touren.

## Ziele

- „Longboard“ ist eine Sportart für Touren und Abschnitte: beim Aufzeichnen in Trail wählbar, in
  Base und Trail an Touren änderbar, im Abgleich, im Senden an Base und im Export.
- „Longboard“ ist ein Routenprofil in Base und Trail. Es minimiert Steigungen und nicht
  asphaltierte Wege, soweit es geht, und verhält sich sonst wie ein Rad.
- Die bisherigen „Rad“-Touren des Nutzers werden einmal auf Longboard umgestellt.

## Nicht-Ziele

- Gehwege und Fußgängerzonen befahren. Entscheidung des Nutzers (2026-12-10): Das Profil fährt
  nur, wo Räder fahren dürfen; die Route ist eine grobe Orientierung.
- Eine harte Grenze für Steigungen. Steigung kostet, je steiler desto mehr, sie verbietet nichts.
- Statistik-Ansichten; die sind das nächste Vorhaben.

## Was auf keinen Fall passieren darf

- Touren anderer Konten (etwa echte Radtouren der Frau des Nutzers) werden umgestellt.
- Die Umstellung läuft am Abgleich vorbei, sodass Base und Trail verschiedene Stände haben.

## Wege, die in Frage kamen

1. **Viertes Profil auf der Fahrrad-Berechnung** (gewählt). Die Radprofile sind dieselbe
   Valhalla-Berechnung `bicycle` mit drei Reglern. Longboard nimmt den Radtyp `road` (der meidet
   Unbefestigtes am stärksten) mit eigenen Vorgaben und eigenem Tempo. Klein, und alles, was
   Räder können (Regler, Abbiegehinweise, Suche mit Wegdistanz), gilt sofort mit.
2. **Kein Profil, nur eine Sportart; geplant wird mit „Rennrad“ und verstellten Reglern.** Noch
   kleiner, aber der Nutzer müsste die Regler bei jeder Route neu stellen, die Zeit wäre mit
   Radtempo gerechnet und eine Route trüge keine Sportart Longboard.
3. **Eigene Berechnung, die auch Gehwege kennt.** Scheidet aus: Der Nutzer will nur Radwege, und
   weder die Fußgänger- noch die Fahrrad-Berechnung kann Belag und Gehwege zugleich.

Der Nutzer hat das Wie abgegeben; Weg 1 ist die Wahl von Claude.

## Sportart

`Activity::Longboard`, gespeichert als `longboard`. Überall dort, wo heute `Bike` steht, analog
zu Rad (Entscheidung des Nutzers: „ansonsten analog zu Rad“):

- Statistikwerte (`core-track/src/params.rs`) und Ortungstakt (1 s) wie Rad.
- Name „Longboard“ in Base (`activity.longboard`), Trail (Aufzeichnen, Tourliste, Name einer
  Aufzeichnung) und im Export (`package.rs`).
- GPX-Import: `<type>` `longboard`, `longboarding`, `skateboard`, `skateboarding` ergeben
  Longboard.
- Reihenfolge in den Listen: Rad, Longboard, MTB, Wandern, Skitour, Sonstiges (Trail behält
  „Sonstiges“ vorn, wie heute).
- Kein Schemawechsel: Die Sportart steht als Text in der Datenbank.

## Routenprofil

`Profile::Longboard`, gespeichert als `longboard`, Anzeige „Longboard“, Farbe `#7cb342`
(in `core-routing/src/model.rs` und `apps/base/ui/src/profile-colors.ts` gleich).

- Valhalla: `bicycle`, `bicycle_type: road`.
- Regler wie bei den Radprofilen, mit den Vorgaben `use_hills` 0,0 · `use_roads` 0,2 ·
  `avoid_bad_surfaces` 1,0. Der Nutzer kann sie je Route verstellen.
- Tempo: `cycling_speed` 15 km/h, fest (kein Regler); Wert des Nutzers für eine normale
  Trainingsrunde. Daraus kommt die Zeitschätzung.
- Eine Route in diesem Profil ergibt beim Fahren die Sportart Longboard (`activity_of`).
- Abbiegehinweise: Klasse der Räder. Suche mit Wegdistanz: Reichweite wie die Räder.
- Reihenfolge der Profile: Wandern, MTB, Trekking, Rennrad, Longboard, Auto, Skitour (manuell);
  in Base gehört es zur Gruppe der Räder.

**Prüfung der Vorgaben (Sache des Bauenden):** Mit der installierten Region drei bis vier Routen
rechnen und mit „Rennrad“ vergleichen: Die Longboard-Route soll weniger Höhenmeter und keinen
unbefestigten Abschnitt haben, wo es eine asphaltierte Alternative gibt. Der Radtyp `road`
schließt sehr schlechten Belag ganz aus. Findet sich deshalb zwischen zwei Punkten, die nur ein
Schotterweg verbindet, gar keine Route, dann stattdessen `hybrid` mit `avoid_bad_surfaces` 1,0
nehmen und das hier vermerken. Die Zahlen sind übliche Werte und Vorschläge von Claude; der
Nutzer stellt sie nach den ersten echten Fahrten nach.

**Ergebnis der Prüfung (2026-12-10, Region „Hauptregion“, 14 Routen von 3–12 km in und um
München, im Isartal, bei Starnberg, Andechs und Bad Tölz; dazu Bahnhof Tegernsee – Neureuth):**

- Es bleibt bei `road`; das Tempo kommt mit 13,5–14,4 km/h heraus (Rennrad: rund 22,5).
- **`avoid_bad_surfaces` geht höchstens mit 0,99 an Valhalla**, auch wenn der Regler auf 1
  steht; auf Wunsch des Nutzers (2026-12-10) gilt das für alle Radprofile. Bei genau 1 sperrt Valhalla rauen Belag ganz und beendet die Route ohne Fehler am
  letzten glatten Weg: Zur Neureuth endete sie nach 1,2 km und 1,7 km vor der Hütte. Die im
  Entwurf vorgesehene Ausweichlösung `hybrid` findet dort gar keine Route. Mit 0,99 kommt die
  Route an (4,3 km), und der Belag kostet weiter viel: Durch den Englischen Garten nimmt
  Longboard 0,4 km, zwischen Bad Tölz und Lenggries 0,3 km Umweg statt der Kieswege.
- Der Steigungs-Regler wirkt bei Valhalla nur schwach: Zwischen 0 und 1 ändert sich die Route
  selten und um wenige Höhenmeter.
- Gegenüber „Rennrad“ hat Longboard auf einigen Routen bis zu 11 m mehr Anstieg, weil es
  Radwege den Straßen vorzieht (`use_roads` 0,2); mit 0,5 folgt es der Rennrad-Route. Das bleibt
  so, weil der Nutzer Radwege bevorzugt; der Regler steht ihm je Route offen.

## Umstellung der alten Touren

Entscheidung des Nutzers (2026-12-10): alle „Rad“-Touren werden Longboard; die etwa zwei echten
Radtouren setzt er von Hand zurück.

- Einmaliger Lauf, kein Knopf in der App und keine Datenbank-Migration: ein kleines Werkzeug
  (Beispielprogramm in `core-app`), das im Datenordner von Base für das Konto des Nutzers jede
  Tour und jeden Abschnitt mit „Rad“ über den normalen Weg (`set_track_activity` /
  `set_section_activity`) auf Longboard setzt. So rechnet es die Statistik neu und der Abgleich
  trägt die Änderung zu Trail. Abschnitte mit anderer Sportart (MTB, Wandern) bleiben.
- Entscheidung des Nutzers (2026-12-10): Eine als Rad geführte Tour, deren Name auf „ Rad“
  endet (so benennt Trail eine Aufzeichnung: „2026-12-09 13:24 Rad“), heißt danach „… Longboard“.
  Andere Namen bleiben.
- Erst ein Probelauf, der nur auflistet, was er ändern würde; dann der echte Lauf.
- Claude führt es einmal aus, nach einer Sicherung des Datenordners (Base geschlossen) und
  erst, wenn Base und Trail die neue Version haben und alle Geräte abgeglichen sind: Touren, die
  Base noch nicht hat, werden nicht umgestellt, und die Umstellung gilt als jüngste Änderung der
  Tour. Geplante Routen bleiben, wie sie sind.

## Reihenfolge beim Ausrollen

Eine ältere App kann `longboard` nicht lesen: Der Abgleich einer solchen Tour schlägt dort fehl.
Deshalb: neue Version in Base und auf jedem Telefon mit Trail installieren, dann erst umstellen
oder die erste Longboard-Tour aufzeichnen. Sky ist nicht betroffen (nur Flüge).

## Tests

- Kern: Namen hin und zurück, Valhalla-Anfrage des Profils (Typ, Regler, Tempo), `activity_of`,
  GPX-Import, eine Longboard-Tour durch Abgleich und Senden.
- Base und Trail: Longboard in den Listen wählbar; die vorhandenen UI-Tests um den Eintrag
  ergänzt.
- Werkzeug: Probelauf ändert nichts; echter Lauf ändert nur „Rad“, nur das gewählte Konto.
- Am Gerät durch den Nutzer: eine Route planen, eine kurze Fahrt aufzeichnen, Abgleich zu Base.

## Ergebnis am Mac und iPhone (2026-12-10)

- **Trail:** Kern mit `build-core.sh` neu gebaut. `apps/trail/scripts/test.sh`: alle 225
  Unit-Tests grün, darunter `testLongboardIsOfferedAfterTheBikes`; von 115 UI-Tests 114 grün,
  darunter die Wahl der Sportart mit Longboard. Gescheitert ist nur
  `RecordingUITests.testSwitchActivityInBar`, der als wackelig bekannt ist
  (`2026-12-08-ergebnis-ui-trail-mac.md`). Der UI-Test, der im Planer „Longboard“ wählt, entfällt
  nach Entscheidung des Nutzers: Der Gerätetest reicht.
- **Am iPhone:** Planen mit Longboard, eine Aufzeichnung als Longboard und das Teilen der Tour
  funktionieren. Alle Prüfungen sind bestanden.
- **Nebenbei gefunden und behoben:** Auf der halben Stufe zog ein Wisch im Blatt das Blatt zur
  vollen Stufe hoch, statt zu „Speichern“ zu scrollen. Seitdem scrollt der Inhalt auf der halben
  Stufe (`presentationContentInteraction(.scrolls)`, nur dort), und der Griff verschiebt das
  Blatt. Die Höhe der halben Stufe (45 %) bleibt. Neuer UI-Test
  `RoutesUITests.testSaveButtonsReachableAtHalfStep`: Gegen den alten Code scheitert er, das Blatt
  springt auf „full“. Mit dem Fix ist er grün, ebenso die 51 übrigen Tests aus Planen, Routen,
  Führung, Touren, Aufnahme und Abnahme. Am iPhone bestanden.
- **Offen (auf Linux):** neues Base installieren, Datenordner sichern, `retag_activity` als
  Probelauf, dann mit `--apply`; Abgleich und Blick in Trail.
