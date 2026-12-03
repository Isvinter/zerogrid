# Entwurf: Suche nach Postleitzahl

Stand: 2026-12-03 · Status: freigegeben · Gehört zu: `2026-12-03-hausnummern-design.md` (gleicher PR)

## Anlass

Beim Handtest der Hausnummern (Nördliches Alpenvorland–Nordtirol) fand eine eingegebene PLZ
nichts. Im Hausnummern-Entwurf war PLZ-Suche ein Nicht-Ziel; seit der Schlussprüfung wird eine
PLZ nur übergangen, damit eingefügte Adressen funktionieren. Der Nutzer will die PLZ im selben
Suchfeld finden, gleich in diesem PR, damit die Regionen nur einmal neu gebaut werden müssen.

## Ziele

- `83646`, `6020`, `83646 Bad Tölz`, `6020 Innsbruck` finden einen Treffer „83646 Bad Tölz“
  der Art **PLZ**, auch außerhalb des Umkreises (wie Orte).
- Eine PLZ neben einer Hausnummer wird weiter übergangen (eingefügte Adresse findet das Haus).
- Peru-Lücke aus der Nachprüfung schließen: „Av. Arequipa 1234, Lima 15046“ behält die 1234
  als Hausnummer (eine 5-stellige PLZ zählt nicht als „weitere Zahl“).

## Nicht-Ziele

- PLZ-Flächen (`boundary=postal_code`), Grenzen auf der Karte, PLZ in Treffern anderer Arten.
- Teil-PLZ beim Tippen über die Präfixsuche hinaus (die Volltextsuche findet `836` → `83646` schon).

## Betrachtete Wege

| Weg | Abwägung |
|---|---|
| **Eintrag pro PLZ aus `addr:postcode` der Adressen** (gewählt) | Daten sind schon im Bau vorhanden, kein neuer OSM-Filter, wenige Einträge (einige Tausend), Platz vernachlässigbar. |
| PLZ-Flächen `boundary=postal_code` | In OSM lückenhaft (DE gut, AT/IT kaum), zusätzlicher Filter und Flächenlogik. |
| PLZ als Spalte jeder Adresse | Sucht Häuser statt Gebiete; viel größer, und „83646“ allein soll den Ort zeigen, nicht 5 000 Häuser. |

## Entwurf

**Bau (`tools/search-index`):** Rohadressen merken zusätzlich `addr:postcode` (getrimmt) und
`addr:city`. Danach je PLZ-Wert: Adressen in Gruppen, wenn sie höchstens 10 km auseinander
liegen (gleiche PLZ in zwei Ländern ergibt zwei Einträge). Jede Gruppe wird ein Eintrag
`Kind::Place`, `subtype = "postcode"`, Name = PLZ, Ort = häufigster `addr:city` der Gruppe,
sonst `towns.locate`, Position = Adresse nächst dem Mittel. Auch Adressen, die verworfen
wurden, zählen für die PLZ. `SearchInfo` bekommt `postcodes` (`#[serde(default)]`).
Deterministische Reihenfolge wie bei F7.

`Kind::Place` mit Subtyp statt neuer Art, damit ältere Apps (Trail ohne Update) die Datei ohne
Fehler lesen; sie zeigen den Treffer als „Ort 83646“.

**Suche (`core-search`, `core-app`):**
- `kept_pieces`: Eine reine Ziffernfolge mit 5+ Stellen zählt nicht als „weitere Zahl“
  (Peru-Fix).
- Ohne Hausnummer bleiben PLZ-Stücke im Text, damit die Volltextsuche den PLZ-Eintrag findet.
  Mit Hausnummer werden sie wie bisher entfernt.
- Findet eine Eingabe mit PLZ-Stück nichts (alte Pakete ohne PLZ-Einträge), sucht die App
  noch einmal ohne die PLZ-Stücke, damit „83646 Bad Tölz“ wenigstens Bad Tölz findet.
- PLZ-Einträge sind Orte: gefunden auch außerhalb des Umkreises. Rang: Hat die Eingabe die
  PLZ als ganzes Wort, steht der PLZ-Treffer vor allen Orten (`match_rank` 0).
- `core_app::SearchHit.kind` ist `"postcode"` für Orte mit Subtyp `postcode`.

**Anzeige:** Base `search.kind.postcode` = „PLZ“; Trail `case "postcode": return "PLZ"`.

**Prüfung:** Unit-Tests für das Zählen der Zahlen (Peru), Bau-Tests (Gruppe, zwei Länder,
`addr:city`, Determinismus), App-Tests (`83646`, `83646 Bad Tölz` auf neuem und altem Paket,
`Marktstraße 12, 83646 Bad Tölz` unverändert, PLZ außerhalb des Umkreises), danach
Testbau Alpenraum-Ost: Zahl der PLZ, Größe, Stichproben.
