# Mit Konto zählt der Abgleich, nicht das Senden

Stand: 2026-12-09 · vom Nutzer freigegeben (kleine Änderung)

## Worum es geht

Seit dem Abgleich über den Server kommen Touren und Flüge von selbst zu Base. Trail zeigt sie
trotzdem weiter als „nicht gesendet“ und bietet „Neue an Base senden“ an, was unterwegs nur
„Base ist nicht erreichbar“ meldet. Es sieht aus, als fehle etwas, obwohl alles am Server liegt.
Wunsch des Nutzers (2026-12-09): Mit laufendem Abgleich soll nichts mehr als „nicht gesendet“
gelten; der direkte Weg zu Base bleibt möglich, damit alles auch ohne Server geht, ist aber
nicht mehr nötig.

## Was ein Telefon wissen kann

Trail und Sky wissen, ob ein Eintrag **am Server** liegt. Ob Base ihn schon geholt hat, erfahren
sie nicht; Base holt ihn von selbst, sobald es läuft (alle 60 s). Die Anzeige richtet sich
deshalb nach dem Stand am Server.

## Regel

Sie gilt je Tour und je Flug, nicht für die App als Ganzes: **Wird ein Eintrag von einem Konto
abgeglichen** (er hat einen Abgleich-Stand: am Server, wird hochgeladen, unvollständig, Fehler),
dann

- zeigt er nur noch das Zeichen des Abgleichs; „nicht gesendet“ und „Neues seit dem Senden“
  entfallen. Stände eines direkten Sendens, die eine Antwort brauchen („In Base bestätigen“,
  „In Base gelöscht“, „unvollständig“), bleiben sichtbar.
- zählt er nicht mehr für „Neue an Base senden (n)“. Der Knopf erscheint nur, wenn es Einträge
  ohne Abgleich gibt; mit Konto ist das in der Regel keiner, und der Knopf ist weg.
- bleibt das direkte Senden als Nebenweg: in Trail in der geöffneten Tour als neutraler Knopf
  „Direkt an Base senden“ (nicht mehr in der aufgeklappten Zeile der Liste und nicht mehr in
  Akzent), in Sky in der aufgeklappten Zeile des Flugs unter demselben Namen. Nur wenn das
  Telefon mit Base gekoppelt ist, wie heute.

Ein Eintrag **ohne** Abgleich (kein Konto, oder Sky: ein Flug ohne erkannten Start) verhält sich
wie heute.

## Nicht Teil davon

- Base, der Server und das Protokoll ändern sich nicht.
- Kein Wissen darüber, ob Base einen Eintrag schon hat.
- Der Schritt „Server ist umgezogen“ (eigener Punkt).

## Wege, die zur Wahl standen

1. **Regel je Eintrag nach seinem Abgleich-Stand** (gewählt): keine neue Einstellung, wirkt von
   selbst, und Einträge ohne Abgleich behalten das Senden.
2. Schalter „Direktes Senden ausblenden“ in den Einstellungen: eine Entscheidung mehr für den
   Nutzer, die das System selbst treffen kann.
3. Nach erfolgreichem Abgleich den Stand „gesendet“ setzen: behauptet etwas, das das Telefon
   nicht weiß (Base könnte tagelang aus sein).

## Umsetzung in Kürze

- **Trail (Swift, Build am Mac):** Liste der Touren (Zeile, Sammelknopf, Zähler), Tour-Ansicht
  (Knopf und Stand); die Regel als reine Funktion mit Unit-Tests; UI-Tests mit und ohne Konto.
- **Sky (JavaScript):** Flugliste und Zähler; die Regel in `ui/logic.js` mit `node --test`, dazu
  der Desktop-Selbsttest mit Konto.
- README an den betroffenen Stellen.

## Stand der Umsetzung (2026-12-09)

- **Sky:** gebaut; die Regel (`SkyLogic.sendView`) mit `node --test` geprüft, der
  Desktop-Selbsttest mit Kopplung und Konto läuft ohne Skriptfehler durch. Er koppelt und meldet
  sich aber nacheinander an: Die Liste mit Kopplung **und** Konto zugleich hat noch niemand in der
  laufenden App gesehen. Kein iOS-Build.
- **Trail:** unter Linux geschrieben, nie gebaut; geprüft sind die Syntax (`swiftc -parse`) und
  die Regel `SendRule` in einer Probe-Datei. Unit-Tests `SendRuleTests` sind geschrieben, nicht
  gelaufen. Ein UI-Test mit Konto fehlt (die UI-Tests haben keinen Server mit Konten).
- **Am Mac und iPhone zu prüfen:** `apps/trail/scripts/test.sh` (der Kern ist unverändert, kein
  `build-core.sh` nötig); mit Konto: keine Tour zeigt „nicht gesendet“, über der Liste steht kein
  „Neue an Base senden“, die aufgeklappte Zeile hat nur „Ansehen“ und „Löschen“, in der Tour
  steht „Direkt an Base senden“ neutral und nur bei gekoppeltem Trail, und es sendet wie zuvor;
  in Sky dasselbe auf der Seite „Flüge“. Ohne Konto (oder abgemeldet): alles wie bisher.

## Ergebnis am Mac und iPhone (2026-12-10)

- **Trail:** am Mac gebaut. `apps/trail/scripts/test.sh`: alle 224 Unit-Tests grün, darunter
  die vier `SendRuleTests`; von 105 UI-Tests im ersten Lauf 103 grün. `testHeadingCone` und
  `testSlopeOpacityDrag` waren in der Wiederholung grün. `RecordingUITests.testSwitchActivityInBar`
  scheitert ab und zu (Wartezeit 5 s für „Wandern ▾“), auf dem Branch in zwei von vier Läufen,
  auf `main` in einem Lauf grün. Er ist schon in `2026-12-08-ergebnis-ui-trail-mac.md` als
  wackelig vermerkt, und diese Änderung berührt die Aufnahme nicht. Als Update über die
  installierte App aufs iPhone gebracht.
- **Sky:** `node --test` auch am Mac grün (13 Tests). iOS-Build (`cargo tauri ios build --debug`)
  als Update aufs iPhone gebracht.
- **Am iPhone, Server auf dem Surface (Dauerbetrieb):** In Trail und Sky (Seite „Flüge“) mit
  Konto **und** Kopplung zugleich: kein „nicht gesendet“, kein Sammelknopf, in der Zeile nur
  „Ansehen“ und „Löschen“ (Trail) bzw. „Direkt an Base senden“ neutral in der Zeile (Sky). In
  der Tour steht „Direkt an Base senden“ neutral und nur bei Kopplung (Trail), und es sendet wie
  zuvor. Ohne Konto ist alles wie bisher. Alle Prüfungen sind bestanden.
