# Ergebnis des Gerätetests: Packlisten, Meilenstein 4 (Trail)

Stand: 2026-12-11 · Branch `feature/packlisten-4`, geprüft ab `c8fe111` · Übergabe
`docs/superpowers/plans/2026-12-11-uebergabe-packlisten-trail-mac.md`

Getestet auf dem Mac (Xcode 27.2, Simulator iPhone 17 mit iOS 27.2) und dem iPhone 13 Pro Max.
Trail als Build dieses Branchs über die installierte App gespielt (Daten bleiben). Server, Base
und Sky unverändert (`main`).

**Zusammenfassung:** Der unter Linux geschriebene Swift-Code baute beim ersten Versuch ohne
einen Übersetzungsfehler, auch die nie typgeprüften Seiten (`PackTab`, `GearPages`,
`ModulePages`, `PackListPage`) und die Verdrahtung (`TrailSheet`, `CoreHost`, `SyncController`,
`AccountController` mit dem Muster `ClaimNeeded` …). Keine Stelle aus „Worauf der erste Build am
ehesten stößt“ brauchte eine Änderung. Alle Unit-Tests bestanden im ersten Lauf. Von den drei
neuen UI-Tests scheiterten zwei, beide an den Tests selbst, nicht an der App; nach drei kleinen
Korrekturen in `PackUITests.swift` sind alle grün. An der App wurde nichts geändert. Am Gerät
bestanden alle 17 Prüfungen (4 und 17 im Simulator mit dem Testkonto `kim`, siehe dort).

## Build und Tests am Mac

| Prüfung | Ergebnis |
|---|---|
| `apps/trail/scripts/build-core.sh` | Bestanden. In `apps/trail/Generated/outdoor_core.swift` stehen 14 Records `Pack…`, 18 Methoden `pack…`, `onPackChanged()` in `CoreListener` und `ClaimNeeded(tours:routes:flights:gear:modules:message:)`. |
| `xcodegen generate`, Build | Bestanden, ohne Änderung am Code. Keine Warnung in den Dateien dieses Branchs außer `SheetModel.swift:120` (`collapsed` aus nicht isoliertem Kontext), die es schon auf `main` gab; die übrigen Warnungen ebenso schon auf `main`. |
| `PackTextsTests`, `PackInputTests`, `PackControllerTests` | 16, 5 und 23 von 23 bestanden, im ersten Lauf. |
| Unit-Tests (`ZeroGridTrailTests`) | 312 von 312 bestanden. |
| `PackUITests` | Erster Lauf: `testEmptyTabLeadsToTheGear` bestanden, die anderen beiden gescheitert (siehe „Korrekturen“). Danach alle drei bestanden. |
| Alle UI-Tests (`ZeroGridTrailUITests`) | 120 von 121 bestanden. `MediaEditUITests.testInsertImageFromLibrary` scheiterte einmal beim Aufbau (Zeile 12, vor jeder Seite dieses Branchs) und war danach zweimal einzeln grün; der Branch berührt weder Test noch Medien, also ein wackelnder Test. |
| Build für das iPhone, `devicectl device install app` | Bestanden, als Update über die vorhandene App installiert. |

## Korrekturen

Alle in `apps/trail/ZeroGridTrailUITests/PackUITests.swift`, nur am Test:

1. **`testPackingListOfARoute`, „Gestrichene zeigen“** (vorher Zeile 160): `pack-removed-toggle`
   steht unter „Gegenstand hinzufügen“ unterhalb des Bildschirmrands; die Liste legt dafür keine
   Zelle an, `waitForExistence` fand ihn nicht. Das Streichen selbst (Wischen, Knopf
   „Streichen“) ging. Jetzt holt `app.reveal(removed)` den Knopf ins Bild, ebenso
   `app.reveal(restore)` für „Zurückholen“.
2. **`testGearWithAnInvalidWeight`, „Helm, 3,1 kg“ statt 310 g** (Zeile 64): `type(_:into:)`
   tippte bei 97 % der Breite ins rechtsbündige Feld „Gewicht“. Stand dort nur „0“, traf der Tipp
   die linke Hälfte der Ziffer, der Cursor stand davor, das Löschen wirkte nicht, und aus „310“
   wurde „3100“. Jetzt tippt der Helfer bei 99,5 %.
3. **`testPackingListOfARoute`, Rückfragen:** iOS 27 legt die Schaltfläche einer
   `confirmationDialog` verschachtelt zweimal mit derselben Kennung an („Multiple matching
   elements found“ für `pack-reset-confirm`). Für `pack-reset-confirm` und `pack-delete-confirm`
   jetzt `.firstMatch`.

## Aufgefallen, nicht geändert

- Die Rückfrage vor „Haken zurücksetzen“ lautet bei einem Haken „Alle 1 Haken entfernen?“
  (`PackTexts.resetQuestion`). Für 1 wäre etwa „Den Haken entfernen?“ besser.

## Prüfliste am Gerät

1. **Update und Schema.** Bestanden.
2. **Fünf Reiter.** Bestanden.
3. **Erster Abgleich.** Bestanden.
4. **Leeres Konto.** Bestanden, im Simulator (iPhone 17, iOS 27.2) mit dem Testkonto `kim` am
   Server, nicht am iPhone (dort hätte der Kontowechsel die Touren vom Gerät gelöscht). Ein
   Wegwerf-UI-Test (nicht im Branch) meldete sich mit Anmeldename und Passwort an und machte
   Bildschirmfotos: Der Reiter erklärt, dass zuerst Gegenstände und Module nötig sind; „Module“
   hat „Modul hinzufügen“ gesperrt, „Lege zuerst Gegenstände an.“ und „Zur Ausrüstung“;
   „Ausrüstung“ zeigt „Noch keine Ausrüstung …“. Keine Seite ist leer.
5. **Gegenstand und Modul anlegen.** Bestanden.
6. **Tastatur über den Feldern.** Bestanden.
7. **Packliste an einer Route.** Bestanden.
8. **Schnell abhaken.** Bestanden.
9. **Wischen zum Streichen.** Bestanden.
10. **Hinzufügen, Zurücksetzen, Entfernen.** Bestanden.
11. **Hell und dunkel.** Bestanden.
12. **Abgleich mit Base, Trail → Base.** Bestanden.
13. **Abgleich mit Base, Base → Trail.** Bestanden.
14. **Gelöscht auf dem anderen Gerät.** Bestanden.
15. **Route verschwindet.** Bestanden.
16. **Ohne Netz.** Bestanden.
17. **Konto wechseln.** Bestanden, im Simulator mit `kim` (wie Prüfung 4). Für `kim` legte der
    Test zwei Gegenstände, ein Modul und an einer Route eine Packliste mit einem Haken an und
    glich ab. Ein frisch gestartetes Trail holte nach der Anmeldung alles vom Server (Reiter:
    Liste „1 von 1“, Ausrüstung 2). Danach „Abmelden“:
    - **„Behalten“:** Das iPhone bleibt an `kim` gebunden („Nicht mehr mit dem Server verbunden …
      Hier lässt sich nur dieses Konto wieder anmelden.“); Liste und Ausrüstung bleiben im
      Reiter stehen, wie die Touren. Das ist so gewollt und kein Kontowechsel.
    - **„Vom iPhone löschen“** (der Weg zu einem anderen Konto): Schon das erste Bild des Reiters
      direkt danach zeigt nichts mehr von `kim` („Noch keine Packliste“, Ausrüstung 0, der
      Hinweis für ein leeres Konto); Ausrüstung und Module sind leer, „Modul hinzufügen“
      gesperrt.

## Für die nächste Überarbeitung von Trail

Wunsch aus dem Gerätetest, unabhängig von den Packlisten (gilt für alle Reiter):

- **Ganz hochgezogenes Blatt:** Der Hinweis „Tippen auf die Karte setzt einen Wegpunkt“ und die
  Leiste mit dem Auswahlfeld der Sportart und dem Knopf „Aufnehmen“ sollen dort wegfallen. Sie
  nehmen nur Platz weg und bringen bei ganz hochgezogenem Blatt nichts.
- **Halb hochgezogenes Blatt:** bleibt, wie es ist (Hinweis und Leiste sichtbar).

## Offen

- `MediaEditUITests.testInsertImageFromLibrary` wackelt gelegentlich beim Aufbau.
