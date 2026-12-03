# Entwurf: Hausnummern in Suche und Karte

Stand: 2026-12-03 · Status: freigegeben

## Anlass und Ziel

Schritt 2 des Map-Builders nach der Vorlagenwahl (PR #25). Die Suche findet heute Orte,
Straßen und POIs, aber keine Adressen: „Marktstraße 12 Bad Tölz“ landet irgendwo an der
Marktstraße. Wer eine Ferienwohnung, einen Gastgeber oder einen Treffpunkt mit Adresse hat,
will genau beim Haus landen und dorthin routen. Die Karte zeigt die Nummern ebenfalls nicht,
obwohl die Basiskarte sie enthält.

Wie alles in ZeroGrid: vollständig offline, keine Daten gehen nach außen.

## Ziele

- Eine Eingabe aus Straße (oder Ort) und Hausnummer, optional mit Ort, findet das Haus:
  `Marktstraße 12`, `Marktstraße 12 Bad Tölz`, `Bad Tölz Marktstraße 12a`, `Jachenau 12`.
- **Gibt es die Nummer nicht, zeigt die Suche die nächstgelegene vorhandene Nummer derselben
  Straße** mit dem Hinweis, dass die gesuchte nicht gefunden wurde (Entscheidung des Nutzers).
- Adressen ohne Straße (`addr:place`, in Dörfern häufig) werden gefunden: Ort + Nummer.
- Die Karte zeigt Hausnummern bei starkem Zoom (Base, Trail; beide nutzen dieselben Stile).
- Gilt für Base und Trail, weil beide `core-app` nutzen.

## Nicht-Ziele

- Interpolierte Nummern (`addr:interpolation`-Linien), Postleitzahlen-Suche, Eingabe „Nr.“.
- Hausnummern im Flugstil von Sky (`flying.json`).
- Rückwärtssuche (Tippen auf die Karte → Adresse).
- Bessere Daten, wo OSM keine hat (Peru hat wenige Hausnummern; dann gibt es eben keine).
- Die offenen Ranking-Lücken aus `later-search-minors` (Ortsgröße, `Muenchen`/`München`).

## Anti-Ziele

- **Installierte Pakete ohne Adressen müssen weiter suchbar bleiben.** Die Format-Nummer
  `SEARCH_FORMAT` bleibt 1; die Adresstabelle ist optional. Ohne sie sucht ein Paket wie bisher.
- Die Suche ohne Hausnummer darf nicht langsamer oder schlechter werden.
- Die Suchdatei darf nicht in die Größenordnung „eine Zeile pro Adresse im Volltext-Index“
  wachsen (Österreich ≈ 250 MB).

## Betrachtete Wege

| Weg | Abwägung |
|---|---|
| A: Jede Adresse als Eintrag im Volltext-Index | Kaum neuer Code, aber ≈ 250 MB für Österreich, langsamere Suche, und „nächste Nummer“ ist nicht abbildbar, weil der Index nicht weiß, welche Nummern zu einer Straße gehören. |
| **B: Eigene Adresstabelle an den Straßen- und Orts-Einträgen** (gewählt, Nutzer) | Straße wird wie heute gefunden, die Nummer in einer kleinen Tabelle nachgeschlagen. ≈ 50–80 MB für Österreich; „nächste Nummer“ ergibt sich direkt. Aufwand: Zuordnung Adresse → richtiges Straßenstück beim Bau. |
| C: Wie B, Nummern einer Straße zusammengepackt | ≈ 25 MB, aber viel eigener Pack-Code; lohnt bei ~1-GB-Paketen nicht. |

## Entwurf

### Karte

Die Basiskarte (Planetiler, OpenMapTiles-Schema) hat die Ebene `housenumber` mit dem Feld
`housenumber` bereits bis Zoom 14 (gemessen: 969 Nummern in einer Z14-Kachel bei Bad Tölz).
`scripts/make-style.py` bekommt eine Symbol-Ebene `housenumber`:

- Quelle `basemap`, `source-layer: housenumber`, `minzoom` 17.
- Kleine graue Schrift (Noto Sans Regular, ~10–11 px), heller Halo, keine Kollision mit
  wichtigeren Beschriftungen erzwingen (`text-allow-overlap: false`, `text-optional`).
- Liegt unter Straßennamen und POIs.
- In `topo-summer.json` und `topo-winter.json` (und der Dunkel-Variante, soweit `core-maps`
  sie aus diesen ableitet). Nicht in `flying.json`.

Kein Neubau der Pakete nötig; der Stil kommt mit dem App-Update.

### Suchdatei: Adresstabelle

Neue Tabelle in `search.sqlite`, nur in neu gebauten Paketen:

```sql
CREATE TABLE address (
    owner INTEGER NOT NULL,   -- entry.id der Straße (kind 1) oder des Orts (kind 0)
    number TEXT NOT NULL,     -- normalisierte Nummer zum Vergleichen, z. B. "12a"
    shown TEXT NOT NULL,      -- Nummer wie in OSM, z. B. "12 a" oder "12/1"
    lat REAL NOT NULL,
    lon REAL NOT NULL
);
CREATE INDEX address_owner ON address (owner, number);
```

`meta` bekommt `addresses = 1`. Der Leser prüft diesen Schlüssel; fehlt er, gibt es keine
Adresssuche. `SEARCH_FORMAT` bleibt 1.

Ob `shown` gespeichert oder aus `number` abgeleitet wird, und ob Koordinaten als Ganzzahlen
(1e-6 °) gespeichert werden, entscheidet der Bauende nach gemessener Größe.

### Bau (`build-region.sh`, `tools/search-index`)

- `osmium tags-filter` nimmt zusätzlich `nwr/addr:housenumber` mit.
- Pass 2 sammelt Adressen: Nummer, `addr:street` oder sonst `addr:place`, Position
  (Mittelpunkt wie bei POIs). Ein Objekt, das zugleich POI ist, bleibt POI **und** wird Adresse.
- **Zuordnung zu `addr:street`:** an das zusammengeführte Straßenstück (`streets.rs`, Gruppen
  nach Verbindung) mit gleichem Namen, das der Adresse am nächsten liegt, höchstens 500 m
  entfernt. Straßennamen werden über `normalize` verglichen, Nummern über die eigene
  Normalform (siehe Suche). Dazu muss `into_merged` die Ecken (oder ein
  Gitter) der Gruppen behalten, und die Straßen müssen ihre `entry.id` kennen, bevor die
  Adressen geschrieben werden (Straßen zuerst schreiben, dann Adressen).
- **Zuordnung zu `addr:place`:** an den Ort-Eintrag gleichen Namens, der am nächsten liegt
  (höchstens 5 km). Ort-Einträge gibt es heute nur aus Knoten mit
  `place=city…hamlet`; Weiler, Einzelhöfe (`isolated_dwelling`, `farm`, `locality`) und
  Ortsflächen fehlen. Damit in Dörfern nicht ein großer Teil verloren geht (Entscheidung des
  Planers): **gibt es keinen passenden Ort, werden die Adressen eines `addr:place`-Namens wie
  eine Straße behandelt**. Sie werden nach Nähe zu Gruppen zusammengefasst, und jede Gruppe
  wird ein Straßen-Eintrag mit diesem Namen an ihrem Mittelpunkt, Besitzer ihrer Adressen.
- Was sich nicht zuordnen lässt, wird verworfen und gezählt.
- Doppelte Nummer am selben Besitzer (Hausknoten und Gebäude mit gleicher Adresse): nur
  einmal speichern, erste Position gewinnt.
- `SearchInfo` (Manifest) bekommt `addresses` (gespeichert) und `addresses_dropped`, beide mit
  `#[serde(default)]`, damit alte Manifeste weiter lesbar sind.

### Suche (`core-search`, `core-app`)

- **Nummer erkennen** (auf der rohen Eingabe, nicht über `query_words`, das `12/1` in zwei
  Wörter teilt): ein durch Leerzeichen oder Komma abgetrenntes Stück, das mit einer Ziffer
  beginnt und kurz ist (`12`, `12a`, `12 a`, `12/1`, `12-14`), gilt als Hausnummer, wenn es
  genau ein solches Stück gibt. Ein einzelner Buchstabe direkt danach gehört zur Nummer.
  Bleibt kein Rest, ist es keine Adresssuche.
- **Eigene Normalform für Nummern** (`normalize` taugt nicht: es macht aus `12/1` „12 1“ und
  trennt „12 a“ von „12a“): klein, ohne Leerzeichen, `/` und `-` bleiben. Damit gleichen
  sich „12 a“ und „12a“. Gilt beim Bau (`address.number`) und bei der Suche gleich.
- **Normale Suche läuft immer unverändert mit** (Entscheidung des Planers, damit
  „Calle 5“, „Bar 21“, „Avenida 28 de Julio“ nicht schlechter werden). Die Adresssuche ist
  eine zweite Abfrage mit dem Text ohne Nummer; ihre Treffer kommen dazu.
- Für die besten Straßen- und Ortstreffer der zweiten Abfrage wird die Nummer in `address`
  nachgeschlagen. `Hit` bekommt dafür die `entry.id`.
- **Genauer Vergleich**, kein Präfix, auch beim Tippen (Entscheidung des Planers): auf dem
  Weg zu „12“ erscheint kurz die 1; das ist in Ordnung.
- **Treffer genau:** neuer Treffer der Art `address`, Name „Marktstraße 12“ (bei Ort:
  „Jachenau 12“), Ort wie beim Straßeneintrag, Position des Hauses.
- **Nummer fehlt:** Treffer der Art `address` mit der nächstgelegenen Nummer derselben
  Straße: zuerst die numerisch nächste Zahl (bei Gleichstand die kleinere), bei gleicher
  Zahl der nächste Buchstabe; dazu ein neues Feld `asked_number` = „12“. Hat die Straße gar
  keine Nummern, bleibt es beim Straßentreffer wie heute.
- **Ersatztreffer nur, wenn keine Straße die Nummer genau hat**, und höchstens einer je
  Straße (Entscheidung des Planers; sonst füllen zehn „Hauptstraße“-Ersatztreffer die Liste).
- **Ortsname in der Eingabe hebt den Umkreis auf** (Entscheidung des Nutzers): Enthält die
  Eingabe außer Straße und Nummer einen Ortsnamen (`Marktstraße 12 Bad Tölz`), wird die
  Adresse in diesem Ort gesucht, egal wie weit er weg ist. Ohne Ortsnamen gilt der Umkreis
  wie heute. Das betrifft den Umkreis-Filter und `share_limit` in `core-app`; die
  Adress-Abfrage braucht dafür eigene Grenzen, nicht die Distanzgrenzen von `search_around`.
- **Gleicher Name mehrfach** (Entscheidung des Nutzers): Gibt es den Ort oder die Straße
  mehrmals (zwei „Dorfstraße 3“ in zwei Orten gleichen Namens), werden alle gelistet, die
  nächste zuerst.
- **Reihenfolge:** Adresstreffer stehen vor allen anderen Treffern derselben Suche und
  ersetzen den Straßentreffer, aus dem sie entstanden sind. Untereinander genaue Treffer
  vor Ersatztreffern, dann nach Entfernung. Adresstreffer außerhalb des Umkreises werden
  nicht ans Ende geschoben wie ferne Orte.
- Mehrere Regionen: Adresstreffer werden wie andere Treffer über `same_thing` entdoppelt.
- Wegstrecke und Zeit (`measure_hits`) gelten auch für Adresstreffer.

`SearchHit` bekommt `asked_number: Option<String>`; `kind` kann `address` sein.

### Anzeige

- Base (`search.ts`, `i18n/de.ts`): `search.kind.address` = „Adresse“. Bei `asked_number` steht
  in der Detailzeile zuerst „Nr. 12 nicht gefunden“.
- Trail (`SearchController.swift`): gleiche Beschriftung und gleicher Hinweis; `SearchHit` in
  der FFI um das Feld erweitern. Kann hier nur kompiliert werden, wenn ein Mac verfügbar ist;
  sonst bleibt der Trail-Teil als ungeprüft markiert (wie fr/si in Sky).

```
 Marktstraße 10
 Adresse · Nr. 12 nicht gefunden · Bad Tölz · 1,2 km
```

### Prüfung

- Unit-Tests für Nummernerkennung, Normalisierung, „nächste Nummer“, Zuordnung zur Straße
  (zwei gleichnamige Straßen in verschiedenen Orten) und `addr:place`.
- `core-search`-Integrationstest mit kleiner Suchdatei; ein Test, dass eine alte Datei ohne
  `address` weiter funktioniert.
- `core-app`-Tests: Ort außerhalb des Umkreises mit Ortsname gefunden, ohne Ortsname nicht;
  zwei gleichnamige Straßen in zwei gleichnamigen Orten, nähere zuerst; „Calle 5“ findet
  weiter den Namenstreffer; Ersatztreffer nur ohne genauen Treffer.
- Echter Bau `isarwinkel-achensee`: Größe vorher/nachher, Zahl gespeicherter und
  verworfener Adressen, Stichproben in Base (Bad Tölz, Lenggries, eine Adresse mit
  `addr:place`), Karte bei Zoom 17+.

## Dem Bauenden überlassen

- Genaue Speicherform der Tabelle (siehe oben), Grenzen 500 m / 5 km nach Messung anpassen.
- Wie viele Straßentreffer nach Nummern abgefragt werden.
- Ob die Größenschätzung in Base angepasst wird (nur wenn der Zuwachs über 5 % liegt).
- Schriftgröße und Farbe der Nummern auf der Karte.
