# Hausnummern in Suche und Karte – Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Die Suche findet Adressen mit Hausnummer, bei fehlender Nummer die nächstgelegene derselben Straße. Die Karte zeigt Hausnummern ab Zoom 17.

**Architecture:** `search.sqlite` bekommt eine optionale Tabelle `address(owner, number, shown, lat, lon)`. Ein Eintrag gehört dort zu einem Straßen- oder Orts-Eintrag. `tools/search-index` ordnet die OSM-Adressen beim Bau zu. `core-search` erkennt die Nummer in der Eingabe und liefert Treffer der neuen Art `Kind::Address`. `core-app` mischt sie vor die übrigen Treffer und hebt den Umkreis auf, wenn ein Ort genannt ist. Base und Trail zeigen die neue Art an. Der Kartenstil bekommt eine Ebene für die Basiskarten-Ebene `housenumber`, die es schon gibt.

**Tech Stack:** Rust (core-search, search-index, core-app, core-ffi/uniffi), SQLite FTS5, Bash (`build-region.sh`, osmium), Python (`make-style.py`), TypeScript (Base UI), Swift (Trail).

**Spec:** `docs/superpowers/specs/2026-12-03-hausnummern-design.md`

## Global Constraints

- `SEARCH_FORMAT` bleibt `1`. Neue Dateien haben `meta.addresses = '1'` und die Tabelle `address`. Fehlt der Schlüssel, gibt es keine Adresssuche, alles andere wie bisher.
- Grenzen: Adresse → Straße gleichen Namens höchstens **500 m**; `addr:place` → Ort-Eintrag gleichen Namens höchstens **5 km**.
- Nummern-Normalform: klein, ohne Leerraum; `/` und `-` bleiben (`"12 A"` → `"12a"`, `"12/1"` → `"12/1"`).
- Nummer wird genau verglichen, nie als Präfix.
- Die normale Suche läuft immer unverändert mit; Adresstreffer kommen dazu.
- Ersatztreffer (`asked_number` gesetzt) nur, wenn es in keiner Region einen genauen Adresstreffer gibt; höchstens einer je Besitzer.
- Adresstreffer stehen vor allen anderen; genaue vor Ersatztreffern; dann nächste zuerst.
- Adresstreffer gelten trotz Umkreis, wenn ein Ort genannt ist (`town_named`); sonst nur innerhalb des Umkreises. Sie kommen nie in die „fernen Orte“.
- Texte: Base nur in `apps/base/ui/src/i18n/de.ts`. `search.kind.address` = „Adresse“, `search.number_missing` = „Nr. {number} nicht gefunden“. Trail: dieselben Wörter.
- Karte: Ebene `housenumber`, `minzoom` 17, nur in `topo-summer`/`topo-winter`, nicht in `flying`.
- Branch `feature/house-numbers`, am Ende GitHub-PR, Merge `--no-ff` lokal nach Rückfrage. Echte Pakete unter `/mnt/data_ssd/Coding/zerogrid/data` nur im Testbau-Task anfassen.

## Review Focus

1. **Alte Suchdatei ohne `address`:** „Marktstraße 12“ liefert den Straßentreffer wie bisher, keinen Fehler und keine leere Liste. → Test in Task 2.
2. **Zahl als Teil eines Namens** („Calle 5“, „Bar 21“, „Avenida 28 de Julio“): Der Namenstreffer bleibt in der Liste. → Test in Task 4.
3. **Nur eine Nummer** („12“) oder zwei Zahlwörter („12 14“): Es gibt keine Adresssuche und keinen Absturz. Die Suche läuft wie bisher. → Test in Task 1.
4. **Gleichnamige Straßen in mehreren Orten** („Dorfstraße 3“ in zwei Orten): Beide werden gelistet, die nähere zuerst. → Test in Task 4.
5. **Hausknoten und Gebäude mit derselben Adresse:** Es entsteht nur ein Treffer, nicht zwei gleiche Zeilen. → Test in Task 3.

---

### Task 1: Hausnummern erkennen und vergleichen (`core-search`)

**Files:**
- Create: `crates/core-search/src/housenumber.rs`
- Modify: `crates/core-search/src/lib.rs` (Modul, Re-Exports)
- Test: Unit-Tests in `housenumber.rs`

**Interfaces:**
- Produces:
  - `pub struct NumberQuery { pub rest: String, pub shown: String, pub key: String }`
  - `pub fn split_house_number(text: &str) -> Option<NumberQuery>`
  - `pub fn number_key(number: &str) -> String`
  - `pub(crate) fn nearest_number<'a>(asked: &str, keys: impl Iterator<Item = &'a str>) -> Option<&'a str>` (Schlüssel rein, bester Schlüssel raus)

- [ ] **Step 1: Tests schreiben**

```rust
#[test] fn splits_number_after_street() {
    let q = split_house_number("Marktstraße 12 Bad Tölz").unwrap();
    assert_eq!((q.rest.as_str(), q.shown.as_str(), q.key.as_str()), ("Marktstraße Bad Tölz", "12", "12"));
}
#[test] fn letter_after_space_belongs_to_number() {
    let q = split_house_number("Marktstraße 12 a").unwrap();
    assert_eq!((q.rest.as_str(), q.key.as_str()), ("Marktstraße", "12a"));
}
#[test] fn slash_and_dash_stay_one_number() {
    assert_eq!(split_house_number("Hauptstr. 12/1").unwrap().key, "12/1");
    assert_eq!(split_house_number("Hauptstr. 12-14, Lenggries").unwrap().rest, "Hauptstr. Lenggries");
}
#[test] fn town_first_works() { assert_eq!(split_house_number("Bad Tölz Marktstraße 12a").unwrap().rest, "Bad Tölz Marktstraße"); }
#[test] fn no_address_search_without_rest_or_with_two_numbers() {
    assert!(split_house_number("12").is_none());
    assert!(split_house_number("Hauptstraße 12 14").is_none());
    assert!(split_house_number("Hauptstraße").is_none());
}
#[test] fn key_folds_case_and_space() { assert_eq!(number_key("12 A"), "12a"); }
#[test] fn nearest_prefers_closest_then_smaller_then_letter() {
    let keys = ["8", "10", "14", "12a", "12c"];
    assert_eq!(nearest_number("11", keys.iter().copied()), Some("10"));   // 10 und 12a gleich weit → kleinere Zahl
    assert_eq!(nearest_number("12b", keys.iter().copied()), Some("12a")); // gleiche Zahl, Buchstabe a/c gleich weit → früherer
    assert_eq!(nearest_number("12", keys.iter().copied()), Some("12a"));
    assert_eq!(nearest_number("x", ["3"].iter().copied()), Some("3"));    // ohne Zahl: irgendeine, nicht None
    assert_eq!(nearest_number("5", std::iter::empty()), None);
}
```

- [ ] **Step 2: `cargo test -p core-search housenumber`** → schlägt fehl (Modul fehlt)

- [ ] **Step 3: Implementieren**

Zerlegung auf der rohen Eingabe, nicht über `query_words`. Teile an Leerzeichen und Kommas. Ein Stück zählt als Nummer, wenn es mit einer ASCII-Ziffer beginnt und höchstens 8 Zeichen hat. Ein direkt folgendes Stück aus genau einem Buchstaben gehört zur Nummer. Bei genau einer Nummer und nicht leerem Rest wird `rest` aus den übrigen Stücken mit einem Leerzeichen dazwischen zusammengesetzt. Für `nearest_number` werden die führenden Ziffern als `u32` gelesen, der Rest ist das Suffix. Sortierschlüssel: `(|n − asked_n|, n, Abstand des ersten Suffix-Buchstabens, Schlüssel)`. Ein Schlüssel ohne Zahl kommt nach allen Schlüsseln mit Zahl.

- [ ] **Step 4: `cargo test -p core-search housenumber`** → PASS; `cargo clippy -p core-search --all-targets` ohne Warnungen
- [ ] **Step 5: Commit** `Recognise and compare house numbers in search input`

---

### Task 2: Adresstabelle schreiben und lesen (`core-search`)

**Files:**
- Modify: `crates/core-search/src/lib.rs` (`Kind::Address`, Felder an `Hit`)
- Modify: `crates/core-search/src/write.rs` (Tabelle, `add` gibt Id zurück, `add_address`)
- Modify: `crates/core-search/src/read.rs` (`addresses`, `id` in Treffern)
- Test: `crates/core-search/tests/search.rs`

**Interfaces:**
- Consumes: `NumberQuery`, `number_key`, `nearest_number` (Task 1)
- Produces:
  - `Kind::Address`, `as_str() == "address"`, Code 3. Steht nie in `entry`, nur in Treffern.
  - `Hit` bekommt zusätzlich `pub id: i64` (Eintrags-Id; bei Adressen die des Besitzers), `pub asked_number: Option<String>` und `pub town_named: bool`.
  - `SearchWriter::add(&mut self, entry: &Entry) -> Result<i64, SearchError>` gibt jetzt die Id zurück.
  - `SearchWriter::add_address(&mut self, owner: i64, shown: &str, lat: f64, lon: f64) -> Result<bool, SearchError>`: `false`, wenn `(owner, number_key(shown))` schon da ist.
  - `SearchIndex::has_addresses(&self) -> bool`
  - `SearchIndex::addresses(&self, query: &NumberQuery, near: (f64, f64), owners: usize) -> Result<Vec<Hit>, SearchError>`

- [ ] **Step 1: Tests schreiben** (Hilfsfunktion baut eine Datei aus Einträgen und Adressen)

- `exact_address_hit`: Straße „Marktstraße“ mit Ort „Bad Tölz“, Adressen 10 und 12. `addresses(split("Marktstraße 12"), near, 20)` liefert einen Treffer: `kind == Address`, `name == "Marktstraße 12"`, `town == Some("Bad Tölz")`, die Position von Nr. 12, `asked_number == None`, `id` = Id der Straße.
- `missing_number_gives_nearest`: gesucht 11, vorhanden 10 und 14 → `name == "Marktstraße 10"`, `asked_number == Some("11")`.
- `town_named_set_when_a_word_matched_only_the_town`: Bei „Marktstraße 12 Bad Tölz“ ist `town_named == true`, bei „Marktstraße 12“ `false`. Bei einem Ort als Besitzer („Jachenau 12“) ist es immer `true`.
- `owners_nearest_first`: zwei „Dorfstraße“ in verschiedenen Orten, beide mit Nr. 3 → zwei Treffer, der nähere zuerst.
- `old_file_without_addresses_still_searches`: Datei mit Straße schreiben, dann über `rusqlite` `DROP TABLE address; DELETE FROM meta WHERE key='addresses'`. Danach ist `has_addresses() == false`, `addresses(..)` liefert `Ok(vec![])` und `search("Marktstraße 12", ..)` findet die Straße.
- `duplicate_address_stored_once`: Zweimal `add_address(owner, "12", ..)` → das zweite liefert `false`.

- [ ] **Step 2: `cargo test -p core-search`** → neue Tests schlagen fehl

- [ ] **Step 3: Implementieren**

Schema und Index wie in der Spec, aber mit den Spalten `owner`, `number` (Schlüssel), `shown`, `lat` und `lon`. `CREATE INDEX address_owner ON address (owner, number)` gehört in `finish`, vor `VACUUM`. `meta.addresses = '1'` wird in `create` gesetzt.

`addresses()`:
1. Ohne `has_addresses` sofort leer zurück.
2. `match_query(query_words(&query.rest))` holen, nur `e.kind IN (0, 1)` und nur Besitzer mit `EXISTS (SELECT 1 FROM address WHERE owner = e.id)`.
3. Beim Durchlaufen die `owners` nächsten Besitzer behalten, wie in `search_around` mit Heap.
4. Für jeden Besitzer genau nach dem Schlüssel suchen, sonst alle Schlüssel holen und `nearest_number` anwenden.
5. Name: `"{besitzer} {shown}"`.
6. `town_named`: Der Besitzer ist ein Ort, oder mindestens ein Wort aus `query_words(rest)` passt auf keinen Term aus `index_terms(besitzer.name)`, weder ganz noch als Präfix.

Bestehende `hit()` und `finish_hit()` setzen `id` aus der Spalte `e.id`, die es schon als Spalte 7 gibt (bei `nearest_in_category` mit ins `SELECT` nehmen). `asked_number` ist dort `None` und `town_named` `false`.

- [ ] **Step 4: `cargo test -p core-search && cargo clippy -p core-search --all-targets`** → PASS; die anderen Crates kompilieren noch: `cargo check --workspace --all-targets` (Struct-Literale von `Hit` in Tests ergänzen)
- [ ] **Step 5: Commit** `Store house numbers in the search file and look them up`

---

### Task 3: Adressen beim Bau zuordnen (`tools/search-index`, `build-region.sh`, Manifest)

**Files:**
- Create: `tools/search-index/src/addresses.rs`
- Modify: `tools/search-index/src/lib.rs` (Pass 2 sammelt, danach zuordnen und schreiben), `streets.rs` (`Merged` behält `vertices`), `main.rs` (Zusammenfassung nennt Adressen)
- Modify: `crates/core-maps/src/manifest.rs` (`SearchInfo`)
- Modify: `scripts/build-region.sh` (tags-filter)
- Test: `tools/search-index/tests/addresses.rs` (Hilfsfunktionen wie in `streets_and_towns.rs`)

**Interfaces:**
- Consumes: `SearchWriter::add -> i64`, `add_address`, `SearchIndex::addresses` (Task 2)
- Produces: `SearchInfo { …, #[serde(default)] addresses: u64, #[serde(default)] addresses_dropped: u64 }`

- [ ] **Step 1: Tests schreiben** (Features mit `addr:*`-Tags als Knoten und als Gebäude-Polygon)

- `address_goes_to_nearest_street_of_that_name`: zwei „Hauptstraße“ in Orten 3 km auseinander, je eine Nr. 5 → beide über `addresses` auffindbar, jede mit dem Ort ihrer Straße.
- `address_too_far_from_street_is_dropped`: Straße 800 m entfernt → `info.addresses_dropped == 1`.
- `addr_place_goes_to_place_entry`: Ort „Jachenau“ (Knoten `place=village`) und Adresse `addr:place=Jachenau`, `addr:housenumber=12` 1 km entfernt → „Jachenau 12“ gefunden, Besitzer ist der Ort.
- `addr_place_without_place_becomes_street_entry`: Drei Adressen `addr:place=Point` ohne passenden Ort → `search("Point")` findet einen Straßentreffer „Point“, und „Point 2“ findet die Adresse. Zwei solche Gruppen 5 km auseinander ergeben zwei Einträge.
- `node_and_building_same_address_once`: Knoten und Gebäude-Polygon mit `Marktstraße 12` → ein Adresstreffer. `info.addresses == 1`.
- `poi_with_address_stays_poi_and_is_address`: Restaurant mit Adresse → Es gibt den POI-Treffer und den Adresstreffer.
- `old_manifest_search_info_still_parses` (in `core-maps`): JSON ohne die neuen Felder lässt sich lesen, beide Werte sind 0.

- [ ] **Step 2: `cargo test -p search-index -p core-maps`** → neue Tests schlagen fehl

- [ ] **Step 3: Implementieren**

Pass 2 nimmt aus jedem Feature mit `addr:housenumber` und Position eine Rohadresse mit: `street` (aus `addr:street`), `place` (aus `addr:place`), `shown` und `(lat, lon)`. Das geschieht zusätzlich zur bisherigen Einordnung.

Nach dem Zusammenführen werden zuerst die Straßen geschrieben, damit ihre Ids bekannt sind. Gleichzeitig entsteht pro `normalize(name)` ein Gitter der Straßenecken mit der Id dazu. Die Zellweite ist 500 m, wie bei `connected` in `streets.rs`. Die Orte aus Pass 1 werden mit ihrer Id nach normalisiertem Namen gemerkt.

Die Zuordnung läuft in dieser Reihenfolge:
1. `addr:street`: die nächste Ecke einer gleichnamigen Straße, höchstens 500 m entfernt.
2. Sonst `addr:place`: der nächste Ort gleichen Namens, höchstens 5 km entfernt.
3. Sonst `addr:place` ohne passenden Ort: in eine Gruppe nach Name. Gruppen entstehen, wenn Adressen höchstens 500 m auseinanderliegen (Union-Find über das Gitter). Jede Gruppe wird ein `Kind::Street`-Eintrag mit diesem Namen. Seine Position ist die Adresse, die dem Mittel der Gruppe am nächsten liegt, seinen Ort liefert `towns.locate`.
4. Sonst wird die Adresse verworfen und gezählt.

`add_address` mit dem Ergebnis `false` (doppelt) wird nicht gezählt. Pseudo-Straßen aus Schritt 3 zählen zu `info.streets`.

`build-region.sh`, `step_search`: an `osmium tags-filter` zusätzlich `nwr/addr:housenumber` hängen.

- [ ] **Step 4: `cargo test -p search-index -p core-maps && cargo clippy -p search-index -p core-maps --all-targets`** → PASS; `bash -n scripts/build-region.sh`
- [ ] **Step 5: Commit** `Attach OSM addresses to streets and places when building the search file`

---

### Task 4: Adresstreffer in der App-Suche (`core-app`, `core-ffi`)

**Files:**
- Modify: `crates/core-app/src/search.rs` (`search_from`, `search_regions`, `best_first`, `SearchHit`, `shown`)
- Modify: `crates/core-ffi/src/search.rs` (`SearchHit.asked_number`, Umwandlung, Test-Literal)
- Test: `crates/core-app/tests/search.rs`

**Interfaces:**
- Consumes: `split_house_number`, `SearchIndex::addresses`, `Hit.{id, asked_number, town_named}`, `Kind::Address`
- Produces: `core_app::SearchHit.asked_number: Option<String>` (serialisiert als `asked_number`), `kind == "address"`; FFI `SearchHit.asked_number: Option<String>`

- [ ] **Step 1: Tests schreiben.** Die Hilfsfunktion `region()` bekommt eine Variante mit Adressen, die über `SearchWriter::add` und `add_address` geschrieben werden.

- `address_first_and_replaces_its_street`: „Marktstraße 12“ → Der erste Treffer ist „Marktstraße 12“ mit `kind == "address"`. Kein Straßentreffer „Marktstraße“ desselben Eintrags.
- `town_named_lifts_radius`: Die Straße liegt 120 km von `NEAR` entfernt im Ort „Ferndorf“. „Marktstraße 12 Ferndorf“ findet die Adresse mit `outside == false`. „Marktstraße 12“ findet sie nicht.
- `same_street_two_towns_nearest_first`: „Dorfstraße 3“ in zwei gleichnamigen Orten (10 km und 30 km entfernt) → zwei Adresstreffer, der 10-km-Treffer zuerst.
- `replacement_only_without_exact_anywhere`: Region A hat in der Marktstraße nur Nr. 10, Region B eine Marktstraße mit Nr. 12. Gesucht „Marktstraße 12“ → nur der genaue Treffer, kein „Nr. 12 nicht gefunden“. Ohne Region B kommt genau ein Ersatztreffer mit `asked_number == Some("12")`.
- `number_in_name_still_found`: POI „Bar 21“ und Straße „Calle 5“ → „Bar 21“ und „Calle 5“ stehen jeweils in der Liste.
- `address_hits_get_route_measure`: mit `RouteFrom` (vorhandener Test-Router) → Ein Adresstreffer hat `route_m` gesetzt.

- [ ] **Step 2: `cargo test -p core-app --test search`** → neue Tests schlagen fehl

- [ ] **Step 3: Implementieren**

1. In `search_from` einmal `split_house_number(text)` aufrufen. Im Closure von `search_regions` hängt, wenn es eine Nummer gibt, `index.addresses(&q, at, ADDRESS_OWNERS)` an die Treffer, mit `const ADDRESS_OWNERS: usize = 20`. Danach fallen die Treffer der Art `Street` weg, deren `id` Besitzer eines Adresstreffers derselben Datei ist.
2. `best_first` sortiert in dieser Reihenfolge: Adresse vor allem anderen, genaue Adressen vor Ersatztreffern, dann wie bisher nach `match_rank` und Entfernung.
3. `same_thing` vergleicht zusätzlich `asked_number`.
4. Nach dem Mischen der Regionen fallen alle Ersatztreffer weg, wenn es mindestens einen genauen Adresstreffer gibt.
5. Umkreis-Filter: Ein Adresstreffer bleibt, wenn er innerhalb liegt oder `town_named` hat. Er kommt immer in `main`, nie in `far_places`.
6. In `shown()` und in der FFI wird `asked_number` übernommen.

- [ ] **Step 4: `cargo test -p core-app -p core-ffi && cargo clippy --workspace --all-targets`** → PASS
- [ ] **Step 5: Commit** `Put address hits first in the app search`

---

### Task 5: Anzeige in Base und Trail

**Files:**
- Modify: `apps/base/ui/src/api.ts` (`SearchHit.kind` um `"address"`, `asked_number: string | null`)
- Modify: `apps/base/ui/src/search.ts` (`hitDetails`)
- Modify: `apps/base/ui/src/i18n/de.ts`
- Modify: `apps/trail/ZeroGridTrail/Search/SearchController.swift` (`kind`, `details`)
- Modify: Trail-Bindings nur, wenn sie im Repo eingecheckt sind und sich ohne Mac erzeugen lassen. Sonst im PR als offen notieren.

**Interfaces:**
- Consumes: `asked_number`, `kind == "address"` (Task 4)

- [ ] **Step 1: Base**: In `hitDetails` steht bei gesetztem `asked_number` zuerst `t("search.number_missing", { number: hit.asked_number })`, dann Art, Ort und Entfernung wie bisher. Neue Texte: `"search.kind.address": "Adresse"`, `"search.number_missing": "Nr. {number} nicht gefunden"`.
- [ ] **Step 2: `cd apps/base/ui && npm run typecheck`** → ohne Fehler
- [ ] **Step 3: Trail**: In `kind()` kommt `case "address": return "Adresse"` dazu. In `details()` steht bei `hit.askedNumber` zuerst `"Nr. \(n) nicht gefunden"`. Hier kann es nicht kompiliert werden; das wird im PR vermerkt.
- [ ] **Step 4: Base starten** (Skill `run`) und die Suche mit echten Mausereignissen bedienen (siehe Memory „UI self-tests with real input“). Ein Paket mit Adressen gibt es erst ab Task 7. Bis dahin zeigt die Prüfung nur, dass die Suche ohne Adressen unverändert läuft.
- [ ] **Step 5: Commit** `Show address hits in Base and Trail`

---

### Task 6: Hausnummern auf der Karte

**Files:**
- Modify: `scripts/make-style.py`; erzeugt `styles/topo-summer.json`, `styles/topo-winter.json`
- Test: `crates/core-maps/tests/style.rs`

- [ ] **Step 1: Test schreiben**: `housenumbers_from_zoom_17`: Beide Topo-Stile haben eine Ebene mit `"source-layer": "housenumber"`, `minzoom` 17 und `text-field` `["get", "housenumber"]`. Sie liegt vor `road-label` in der Liste, wird also darunter gezeichnet. `flying.json` hat keine solche Ebene. Die Dunkel-Variante aus `core-maps` enthält sie ebenfalls.
- [ ] **Step 2: `cargo test -p core-maps --test style`** → FAIL
- [ ] **Step 3**: Die Symbol-Ebene `housenumber` in `make-style.py` vor den Straßennamen einfügen: Quelle `basemap`, Noto Sans Regular in 10–11 px, grau mit hellem Halo, `text-allow-overlap: false`. Danach `python3 scripts/make-style.py` laufen lassen.
- [ ] **Step 4: `cargo test -p core-maps`** → PASS. Base starten, bei Bad Tölz auf Zoom 17–18 gehen und prüfen, dass die Nummern sichtbar sind und Straßennamen und POIs nicht verdecken (Screenshot).
- [ ] **Step 5: Commit** `Show house numbers on the map from zoom 17`

---

### Task 7: Echter Testbau und Messung

- [ ] **Step 1**: Die Größe von `search.sqlite` von `isarwinkel-achensee` notieren: `ls -l /mnt/data_ssd/Coding/zerogrid/data/regions/isarwinkel-achensee/search.sqlite`.
- [ ] **Step 2**: `OUTDOOR_DATA=/mnt/data_ssd/Coding/zerogrid/data scripts/build-region.sh isarwinkel-achensee --steps search,manifest`. Fehlt die Regions-PBF, kommt `osm` dazu.
- [ ] **Step 3**: Neue Größe, `addresses` und `addresses_dropped` aus `search.json` ins PR-Protokoll schreiben. Liegt der Anteil der verworfenen Adressen über 10 %, Stichproben ziehen und die Grenzen (500 m / 5 km) prüfen. Steigt die Paketgröße um mehr als 5 %, die Schätzung in `region-builder` anpassen.
- [ ] **Step 4**: Stichproben mit dem Suchwerkzeug oder in Base: eine Adresse in Bad Tölz, eine in Lenggries, eine fehlende Nummer und eine `addr:place`-Adresse aus der Jachenau. Antwortzeit beim Tippen: höchstens so spürbar wie heute.
- [ ] **Step 5**: Das Paket in Base neu installieren bzw. „Neu bauen“ lassen und den Nutzer bitten, die Suche und die Karte von Hand zu testen. Danach den PR vorbereiten.
