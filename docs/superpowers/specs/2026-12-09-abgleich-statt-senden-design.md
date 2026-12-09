# Mit Konto zählt der Abgleich, nicht das Senden

Stand: 2026-12-09 · Entwurf zur Freigabe (kleine Änderung)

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
