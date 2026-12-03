# Vorlagenwahl in Base – Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** In Base wählt man beim Bauen einer neuen Region die Vorlage Outdoor oder Urlaub; die Regionsliste zeigt die Vorlage und hält Varianten eines Gebiets zusammen.

**Architecture:** `region-builder` kennt Vorlagen schon (`Template`, Skript prüft Kennungsendung und setzt `group`). Neu sind: Vorlage als Parameter von `plan`/`define` samt Schätzung je Vorlage; `RegionInfo` in `core-app` trägt Vorlage und Gruppe und `regions()` sortiert nach Gruppe; die Tauri-Commands reichen die Vorlage durch; das Formular in Base bekommt die Wahl.

**Tech Stack:** Rust (region-builder, core-app, Tauri 2), TypeScript ohne Framework (apps/base/ui), Bash-Baupipeline.

**Spec:** `docs/superpowers/specs/2026-12-03-vorlagenwahl-base-design.md`

## Global Constraints

- In Base wählbar: nur **Outdoor** (Standard) und **Urlaub**. „Fliegen“ wird nicht angeboten, bleibt aber im Baukasten und wird in der Liste als „Fliegen“ angezeigt.
- Urlaub-Kennungen enden auf `-urlaub` (sonst bricht `build-region.sh` ab); Outdoor-Kennungen enden weder auf `-urlaub` noch auf `-fliegen`.
- Schätzung: Outdoor (und Fliegen) 40 MB je 1 000 km² (`40_000.0` B/km², unverändert), Urlaub 20 MB je 1 000 km² (`20_000.0` B/km²). Rückfrage ab 5 GB bleibt.
- „Neu bauen“ nimmt die Vorlage aus der vorhandenen Beschreibung, nie aus dem Formular.
- Beschreibungen und Pakete ohne `template` gelten als Outdoor.
- Texte nur in `apps/base/ui/src/i18n/de.ts`, einfache Sprache.
- Arbeit auf Branch `feature/template-choice`, am Ende GitHub-PR, Merge `--no-ff` lokal (nach Rückfrage beim Nutzer).
- Selbsttests dürfen keine echten Daten anfassen: `OUTDOOR_DATA_DIR` auf einen Temp-Ordner setzen.

## Review Focus

1. **Namenskollision bei Urlaub:** Gibt es `toskana-urlaub` schon, muss die neue Kennung `toskana-2-urlaub` sein, nicht `toskana-urlaub-2` (die Endung ginge verloren, der Bau bräche ab). → Test in Task 1.
2. **Name endet auf „Urlaub“:** „Toskana Urlaub“ als Urlaub-Region darf nicht `toskana-urlaub-urlaub` werden und nicht als Gruppe `toskana` mit einer anderen Region zusammenfallen, die zufällig `toskana` heißt – akzeptiert ist `toskana-urlaub-region-urlaub` (vorhandene Regel `-region` plus Endung). → Test in Task 1.
3. **Outdoor- und Urlaub-Variante desselben Namens:** Outdoor „Toskana“ und Urlaub „Toskana“ bekommen `toskana` und `toskana-urlaub`, also dieselbe Gruppe – keine Zählernummer, weil die Kennungen verschieden sind. → Test in Task 1.
4. **Neu bauen einer Urlaub-Region** schickt keine Vorlage mit und ändert die Beschreibung nicht. → Test in Task 1 (refresh behält `template`).
5. **Noch nicht gebaute Urlaub-Region** (Bau abgebrochen) steht in der Liste als „Urlaub“ in ihrer Gruppe. → Test in Task 2.

---

### Task 1: Vorlage in `region-builder` (Schätzung, Plan, Beschreibung)

**Files:**
- Modify: `crates/region-builder/src/definition.rs` (Konstanten, `Template`, `estimated_bytes`)
- Modify: `crates/region-builder/src/lib.rs:115-150` (`plan`, `define`)
- Test: `crates/region-builder/tests/builder.rs`, `crates/region-builder/tests/definition.rs`

**Interfaces:**
- Produces:
  - `Template::suffix(&self) -> Option<&'static str>`: `Urlaub` → `Some("-urlaub")`, `Fliegen` → `Some("-fliegen")`, `Outdoor` → `None`.
  - `pub fn estimated_bytes(bbox: [f64; 4], template: Template) -> u64`
  - `Builder::plan(&self, bbox: [f64; 4], template: Template) -> Result<BuildPlan, BuildError>`
  - `Builder::define(&self, name: &str, bbox: [f64; 4], template: Template, taken: &dyn Fn(&str) -> bool) -> Result<RegionDefinition, BuildError>` – setzt `definition.template`.
  - `Template` bleibt `Deserialize` mit `rename_all = "lowercase"` (Tauri nimmt `"outdoor"`/`"urlaub"`).

- [ ] **Step 1: Branch anlegen**

```bash
git switch -c feature/template-choice
```

- [ ] **Step 2: Failing tests schreiben**

In `tests/builder.rs` (bestehende Aufrufe von `define`/`plan` auf `Template::Outdoor` umstellen):

```rust
#[test]
fn define_urlaub_ends_in_the_template_suffix() {
    let (builder, dir) = builder("define-urlaub");
    let bbox = [10.5, 46.5, 11.5, 47.5];
    let outdoor = builder.define("Toskana", bbox, Template::Outdoor, &|_| false).unwrap();
    let urlaub = builder.define("Toskana", bbox, Template::Urlaub, &|_| false).unwrap();
    let again = builder.define("Toskana", bbox, Template::Urlaub, &|_| false).unwrap();
    let named = builder.define("Toskana Urlaub", bbox, Template::Urlaub, &|_| false).unwrap();
    assert_eq!(outdoor.id, "toskana");
    assert_eq!(urlaub.id, "toskana-urlaub");
    assert_eq!(urlaub.template, Template::Urlaub);
    assert_eq!(again.id, "toskana-2-urlaub");
    assert_eq!(named.id, "toskana-urlaub-region-urlaub");
    let stored: RegionDefinition = serde_json::from_str(
        &std::fs::read_to_string(dir.join("app/region-defs/toskana-urlaub.json")).unwrap(),
    ).unwrap();
    assert_eq!(stored.template, Template::Urlaub);
}

#[test]
fn define_urlaub_avoids_ids_taken_elsewhere() {
    let (builder, _) = builder("define-urlaub-taken");
    let d = builder
        .define("Toskana", [10.5, 46.5, 11.5, 47.5], Template::Urlaub, &|id| id == "toskana-urlaub")
        .unwrap();
    assert_eq!(d.id, "toskana-2-urlaub");
}

#[test]
fn plan_estimates_urlaub_at_half_the_size() {
    let (builder, _) = builder("plan-urlaub");
    let bbox = [11.5, 46.5, 12.5, 47.5];
    let outdoor = builder.plan(bbox, Template::Outdoor).unwrap().estimated_bytes;
    let urlaub = builder.plan(bbox, Template::Urlaub).unwrap().estimated_bytes;
    assert!((150e6..180e6).contains(&(urlaub as f64)), "{urlaub}");
    assert_eq!(urlaub, outdoor / 2);
}

#[test]
fn rebuilding_keeps_the_template() {
    // like rebuilding_asks_for_fresh_data_and_chooses_the_extracts_again, with a
    // definition of template urlaub (id "mini-urlaub", FAKE_MODE=ok):
    // after build(.., refresh = true, ..) the stored definition still has Template::Urlaub.
}
```

Für `rebuilding_keeps_the_template` den Aufbau des vorhandenen Refresh-Tests übernehmen (Hilfsfunktion `defined` um einen Template-Parameter erweitern oder eine zweite Hilfsfunktion), `FAKE_MODE=ok` setzen wie dort, und danach die Beschreibung lesen: `assert_eq!(stored.template, Template::Urlaub)`.

- [ ] **Step 3: Tests laufen lassen, Fehlschlag prüfen**

Run: `cargo test -p region-builder`
Expected: Kompilierfehler (falsche Zahl Argumente für `define`/`plan`).

- [ ] **Step 4: Implementieren**

- Konstante `BYTES_PER_KM2_URLAUB: f64 = 20_000.0` neben `BYTES_PER_KM2`; `estimated_bytes` wählt nach Vorlage (Fliegen wie Outdoor).
- `define`: Slug wie bisher (inklusive Anhang `-region`, wenn der Slug schon auf `-urlaub`/`-fliegen` endet). Dann `unique_id` über die **Basis** laufen lassen, wobei die geprüfte Kennung `format!("{base}{suffix}")` ist; Ergebnis-Kennung = Basis + Endung. Zählernummer steht also vor der Endung.
- `plan` reicht die Vorlage an `estimated_bytes` durch. `define` setzt `template` in der neuen Beschreibung.

- [ ] **Step 5: Tests laufen lassen**

Run: `cargo test -p region-builder && cargo clippy -p region-builder --all-targets -- -D warnings`
Expected: PASS, keine Warnungen. (`failure_carries_the_tail_of_the_output` ist bekannt wackelig, auch auf `main`; bei Fehlschlag einmal wiederholen.)

- [ ] **Step 6: Commit**

```bash
git add crates/region-builder
git commit -m "Let the region builder define and estimate regions per template"
```

---

### Task 2: Vorlage und Gruppe in `RegionInfo`, Liste nach Gruppe sortiert

**Files:**
- Modify: `crates/core-app/src/regions.rs` (`Definition`, `RegionInfo`, `regions()`, `map_overview()`)
- Test: `crates/core-app/tests/regions.rs`

**Interfaces:**
- Produces: `RegionInfo { …, pub template: String, pub group: String }`. `template` ist `"outdoor"`, `"urlaub"` oder `"fliegen"` (fehlend → `"outdoor"`); `group` ist das Feld `group` aus Manifest bzw. Katalog, sonst bei Beschreibungen die Kennung ohne `-urlaub`/`-fliegen` passend zur Vorlage, sonst die Kennung.
- `App::regions()` liefert die Liste sortiert nach `(group, id)`. `map_overview()` bleibt nach `id` sortiert.
- Consumes: `Manifest::template_name()`, `Manifest::group`, Katalogeintrag `template`/`group` (`crates/core-maps/src/manifest.rs:116-177`).

- [ ] **Step 1: Failing tests schreiben**

```rust
#[test]
fn regions_tell_template_and_group_and_list_groups_together() {
    let (app, _, db) = open("groups");
    let def = |id: &str, template: Option<&str>| {
        let t = template.map(|t| format!(r#", "template": "{t}""#)).unwrap_or_default();
        format!(r#"{{"id": "{id}", "name": "Toskana", "bbox": [11.54, 47.57, 11.56, 47.58], "osm": []{t}}}"#)
    };
    define(&db, "toskana", &def("toskana", None));
    define(&db, "toskana-2", &def("toskana-2", Some("outdoor")));
    define(&db, "toskana-urlaub", &def("toskana-urlaub", Some("urlaub")));

    let regions = app.regions().unwrap().regions;

    let listed: Vec<_> = regions.iter().map(|r| (r.id.as_str(), r.template.as_str(), r.group.as_str())).collect();
    assert_eq!(listed, [
        ("toskana", "outdoor", "toskana"),
        ("toskana-urlaub", "urlaub", "toskana"),
        ("toskana-2", "outdoor", "toskana-2"),
    ]);
}

#[test]
fn installed_region_tells_template_and_group_of_its_package() {
    let (app, _, _) = open("installed-group");
    app.install_local_region(&with_template(package("installed-group-pkg"), None)).unwrap();
    let region = &app.regions().unwrap().regions[0];
    assert_eq!((region.template.as_str(), region.group.as_str()), ("outdoor", "mini"));
}
```

Ein dritter Fall für ein Paket mit `"template": "urlaub"` und `"group": "sylvenstein"` im Manifest (über eine Abwandlung von `with_template`, die auch `group` setzt) prüft, dass `group` aus dem Manifest kommt.

- [ ] **Step 2: Tests laufen lassen, Fehlschlag prüfen**

Run: `cargo test -p core-app --test regions`
Expected: Kompilierfehler, `RegionInfo` hat kein Feld `template`.

- [ ] **Step 3: Implementieren**

`Definition` bekommt `#[serde(default)] template: Option<String>`. Kleine Hilfsfunktion `fn definition_group(id: &str, template: &str) -> String` (Endung `-{template}` abschneiden für `urlaub`/`fliegen`). Alle Stellen, die `RegionInfo` bauen (installiert, Katalog, Beschreibung), füllen die Felder. Am Ende von `regions()` `sort_by` nach `(group, id)`.

- [ ] **Step 4: Tests laufen lassen**

Run: `cargo test -p core-app && cargo test -p core-ffi && cargo clippy -p core-app -p core-ffi --all-targets -- -D warnings`
Expected: PASS. `core-ffi` baut seine eigenen Einträge aus `RegionInfo` (`crates/core-ffi/src/share.rs:57`), die Schnittstelle zu Swift ändert sich nicht.

- [ ] **Step 5: Commit**

```bash
git add crates/core-app
git commit -m "Tell the template and group of each region and list groups together"
```

---

### Task 3: Vorlagenwahl in Base (Commands, Formular, Liste, Selbsttest)

**Files:**
- Modify: `apps/base/src-tauri/src/build.rs` (`region_build_plan`, `region_build_start`)
- Modify: `apps/base/ui/src/api.ts:282-388` (`RegionInfo`, `BuildRequest`, `regionBuildPlan`)
- Modify: `apps/base/ui/index.html:248-262` (Wahl im Formular)
- Modify: `apps/base/ui/src/regions.ts` (Formular, Schätzung, Metazeile)
- Modify: `apps/base/ui/src/i18n/de.ts`
- Modify: `apps/base/ui/src/diagnostics.ts` (Build-Selbsttest)
- Modify: `README.md` (Zeile `OUTDOOR_SELFTEST_BUILD`)

**Interfaces:**
- Consumes: Task 1 (`Template`, `plan(bbox, template)`, `define(name, bbox, template, taken)`), Task 2 (`RegionInfo.template`, `.group`, Sortierung).
- Produces:
  - `region_build_plan(handle, bbox: [f64; 4], template: Template)`
  - `region_build_start(handle, name, bbox, id, refresh, template: Option<Template>)` – `template` gilt nur für neue Regionen; bei `id` wird es ignoriert. Fehlt es bei einer neuen Region: Outdoor.
  - TS: `type MapTemplate = "outdoor" | "urlaub" | "fliegen"`; `RegionInfo.template: MapTemplate; RegionInfo.group: string`; `BuildRequest.template: MapTemplate | null`; `api.regionBuildPlan(bbox, template)`.
  - `OUTDOOR_SELFTEST_BUILD=<w>,<s>,<e>,<n>;<name>[;urlaub]` wählt im Formular die Vorlage.

- [ ] **Step 1: Commands erweitern**

`build.rs` wie unter Interfaces; `define` bekommt `template.unwrap_or_default()`. Aufruf in `diagnostics.ts:3393` (Hang-Test) um `template: null` ergänzen.

- [ ] **Step 2: Formular**

In `index.html` nach dem Namensfeld eine Gruppe von Optionsknöpfen `name="build-template"` mit Werten `outdoor` (vorausgewählt) und `urlaub`, Beschriftungen aus i18n:
- `maps.build.template`: „Vorlage“
- `maps.build.template.outdoor`: „Outdoor – alles, mit Höhen und Wanderkarte“
- `maps.build.template.urlaub`: „Urlaub – Karte, Suche, Routing; etwa halb so groß“

`regions.ts`: Wechsel der Vorlage plant neu (`schedulePlan`), `buildNew` schickt die gewählte Vorlage, `stopSelection` setzt sie auf Outdoor zurück. „Neu bauen“ und „Bauen“ einer nicht gebauten Region schicken `template: null`.

- [ ] **Step 3: Liste**

Die Metazeile beginnt mit dem Vorlagennamen: `maps.template.outdoor` „Outdoor“, `maps.template.urlaub` „Urlaub“, `maps.template.fliegen` „Fliegen“, z. B. „Urlaub · 480 MB · installiert“ bzw. „Urlaub · nicht gebaut“. Während Bau und Download bleibt die Zeile wie heute. Reihenfolge kommt aus dem Kern (Task 2), die Oberfläche sortiert nicht selbst.

- [ ] **Step 4: Selbsttest Bau**

In `diagnostics.ts` (Build-Selbsttest, `spec.split(";")`) ein optionales drittes Feld: `urlaub` klickt den Optionsknopf Urlaub mit `.click()` vor dem Warten auf die Schätzung; `report.template` hält den gewählten Wert, `report.meta` prüft der Aufrufer. README-Zeile entsprechend ergänzen.

- [ ] **Step 5: Prüfen**

Run:
```bash
cargo clippy -p zerogrid-base --all-targets -- -D warnings
cd apps/base/ui && npm run typecheck && cd -
T=$(mktemp -d); OUTDOOR_DATA_DIR="$T" OUTDOOR_DATA="$T/data" OUTDOOR_SELFTEST_SHELL=1 cargo run -p zerogrid-base
```
Expected: keine Warnungen, Typprüfung grün, Shell-Selbsttest `ok: true` ohne `layout_problems` im Bereich Karten.

- [ ] **Step 6: Commit**

```bash
git add apps/base README.md
git commit -m "Choose Outdoor or Urlaub when building a region in Base"
```

---

### Task 4: Echter Testbau und Messprotokoll

**Files:**
- Modify: `docs/MESSPROTOKOLL.md`
- Modify (nur falls nötig): `crates/region-builder/src/definition.rs` (`BYTES_PER_KM2_URLAUB`), dann Test aus Task 1 anpassen

- [ ] **Step 1: Urlaub-Region über die Oberfläche bauen**

Eigener App-Datenordner, damit die installierten Regionen des Nutzers unberührt bleiben; der Name „Cusco Test“ ergibt die neue Kennung `cusco-test-urlaub` und damit einen eigenen Arbeitsordner unter `data/build` (der vorhandene `cusco-urlaub` vom Terminal bleibt unberührt). OSM-Zwischenspeicher (`data/sources`, Peru-Auszug liegt dort) wird mitbenutzt.

```bash
T=$(mktemp -d); OUTDOOR_DATA_DIR="$T" OUTDOOR_SELFTEST_BUILD="-72.1,-13.65,-71.8,-13.4;Cusco Test;urlaub" cargo run -p zerogrid-base
```
Expected: JSON mit `ok: true`, `id: "cusco-test-urlaub"`, Metazeile beginnt mit „Urlaub“, `layout_problems` leer.

- [ ] **Step 2: Größe und Schätzung vergleichen**

Paketgröße aus `report.meta` bzw. dem Manifest der installierten Region unter `$T` gegen die Schätzung aus `report.estimate`. Liegt die Schätzung um mehr als den Faktor 2 daneben, `BYTES_PER_KM2_URLAUB` auf Basis von Cusco und Alpenraum-Ost (2,49 GB auf ca. 130 000 km²) neu setzen und den Test aus Task 1 nachziehen. Kleine Gebiete haben einen festen Sockel; ein Ausreißer allein bei Cusco ist kein Grund zur Änderung.

- [ ] **Step 3: Messprotokoll**

Abschnitt „Vorlagenwahl in Base (2026-12-03)“ in `docs/MESSPROTOKOLL.md`: Gebiet, Vorlage, Dauer, Paketgröße, Schätzung, Entscheidung zum Faktor.

- [ ] **Step 4: Aufräumen und Commit**

```bash
rm -rf "$T"
git add docs/MESSPROTOKOLL.md crates/region-builder
git commit -m "Record the first Urlaub build from Base"
```

Danach anhalten und dem Nutzer zeigen; Push und PR erst nach seiner Freigabe.
