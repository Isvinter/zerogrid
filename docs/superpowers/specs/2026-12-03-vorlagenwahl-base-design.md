# Entwurf: Vorlage wählen beim Bauen in Base

Stand: 2026-12-03 · Status: freigegeben

## Anlass und Ziel

Schritt 3 des Map-Builders war ursprünglich ein großer Umbau: Navigationsgerüst, kleinteilige
Auswahl der Karteninhalte, Anzeige der Datenqualität. Vieles davon gibt es inzwischen
(Leiste mit Bereichen, Flugkarte mit Lufträumen in Base). Die vorhandenen Pakete enthalten
praktisch alles Relevante und sind gut handhabbar. Eine feine Auswahl macht die Sache nur
komplex, ohne viel zu bringen (Nutzer, 2026-12-03).

Übrig bleibt: Beim Bauen in Base zwischen den Vorlagen wählen. Bisher baut Base immer
`outdoor`; `urlaub` lässt sich nur in der JSON-Beschreibung setzen. Eine Urlaub-Karte ist für
Fälle ohne Topo- und Wanderkarte gedacht (Familienurlaub, mehrtägige Longboard-Tour) und
etwa halb so groß, sodass auch größere Gebiete in ein Paket passen.

## Ziele

- Im Formular „Neue Region“ zwischen **Outdoor** (Standard) und **Urlaub** wählen.
- Die Größenschätzung rechnet je Vorlage.
- Die Regionsliste zeigt die Vorlage; Varianten desselben Gebiets stehen untereinander.
- „Neu bauen“ behält die Vorlage der Region.

## Nicht-Ziele

- **Fliegen** in Base. Sky kommt mit Outdoor-Paketen zurecht (Flug-Ebene ist drin, Routing
  bleibt ungenutzt); der einzige Vorteil wäre etwas Platz. Die Vorlage bleibt im Baukasten
  für Kommandozeile und späteren Server.
- Feinere Auswahl einzelner Ebenen oder Zoomstufen.
- Anzeige der Datenqualität (Zahl der Orte, Straßen, POIs).
- Auf- und zuklappbare Gruppen in der Liste.
- Hausnummern (eigenes Vorhaben, als Nächstes) sowie Server, Aufteilung großer Gebiete in
  Pakete und Aktualisierung in Trail (gehört zum Server-Vorhaben).

## Anti-Ziele

- Ein Bau überschreibt nie ein Paket einer anderen Vorlage (heute schon vom Skript und von
  `check_template` verhindert, das muss so bleiben).
- Bestehende Beschreibungen ohne `template` bauen weiter als Outdoor.

## Betrachtete Wege

| Weg | Abwägung |
|---|---|
| **Vorlage als Feld im Bauauftrag von Base** (gewählt) | `region-builder` (`Template`) und `build-region.sh` können Vorlagen schon, inklusive Kennungsendung `-urlaub` und `group`. Es fehlt nur der Weg von der Oberfläche bis in die Beschreibung. |
| Feinere Auswahl einzelner Ebenen | Vom Nutzer verworfen: viel Aufwand, kaum Nutzen. |
| Alle drei Vorlagen anbieten | Fliegen bringt in Base keinen Vorteil (siehe Nicht-Ziele), vom Nutzer gestrichen. |

Es gibt nur einen sinnvollen Weg; Entscheidung des Nutzers: Outdoor und Urlaub, kein Fliegen.

## Entwurf

```
 Neue Region
 [Gebiet auf Karte wählen]
 Name:    [Toskana              ]
 Vorlage: (•) Outdoor – alles, mit Höhen und Wanderkarte
          ( ) Urlaub  – Karte, Suche, Routing; etwa halb so groß
 ca. 180 × 140 km · geschätzt 480 MB
 [Bauen]

 Toskana            Urlaub · 480 MB · installiert   [Anzeigen] [Neu bauen] [Löschen]
 Cusco              Outdoor · 20 MB · installiert   …
 Cusco              Urlaub · 10 MB · installiert    …
```

- **Bauauftrag:** `region_build_start` und `region_build_plan` bekommen die Vorlage. Die
  neue Beschreibung in `region-defs` trägt sie; die Kennung bekommt bei Urlaub die Endung
  `-urlaub`, wie es `build-region.sh` verlangt. Bei Kollision zählt `unique_id` wie bisher.
- **Schätzung:** Outdoor bleibt bei 40 MB je 1 000 km². Urlaub bekommt rund 20 MB je
  1 000 km² (aus Alpenraum-Ost Urlaub: 2,49 GB auf etwa 130 000 km²). Nach dem echten
  Testbau nachziehen. Die Rückfrage ab 5 GB bleibt.
- **Neu bauen:** nimmt die Vorlage aus der vorhandenen Beschreibung, nie aus dem Formular.
- **Liste:** `RegionInfo` bekommt Vorlage und Gruppe (aus Manifest oder Katalog, sonst aus
  der Beschreibung bei noch nicht gebauten Regionen). Die Metazeile beginnt mit dem
  Vorlagennamen (Outdoor, Urlaub, Fliegen für Pakete aus der Kommandozeile). Sortierung so,
  dass Regionen derselben Gruppe untereinander stehen. Pakete ohne Vorlage gelten als Outdoor.
- **Texte** in `i18n/de.ts` (und den anderen Sprachen, die Base führt).

## Prüfung

- Tests: Beschreibung mit Vorlage Urlaub (Kennung, Feld), Schätzung je Vorlage, „Neu bauen“
  behält die Vorlage, `RegionInfo` liefert Vorlage und Gruppe, Sortierung nach Gruppe.
- Layoutprüfung der Selbsttests um die Vorlagenwahl erweitern.
- Einmal echt: eine kleine Urlaub-Region in Base bauen (z. B. Cusco), Größe und Dauer ins
  `docs/MESSPROTOKOLL.md`, Schätzfaktor nachziehen.

## Dem Umsetzer überlassen

- Form der Wahl (Optionsknöpfe oder Auswahlliste) im Stil der Seitenleiste.
- Genaue Sortierung innerhalb einer Gruppe und der Liste insgesamt.
- Ob die Vorlage in `RegionInfo` als Zeichenkette oder Aufzählung übergeben wird.
