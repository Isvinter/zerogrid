# UI-Runde, Meilenstein 1 (Grundlage): Umsetzungsplan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Alle drei Apps beziehen Farben und Formen aus einer Quelle, haben „Einstellungen → Konto“ und „Einstellungen → Verbindungen“ an derselben Stelle mit denselben zwei Verbindungskarten, und ein einziger QR-Code von Base setzt die Adresse und koppelt.

**Architecture:** `design/tokens.json` und `design/components.css` sind die Quelle; `scripts/make-tokens.py` erzeugt daraus eingecheckte Dateien für Base (CSS), Sky (CSS) und Trail (Swift). In Base und Sky werden vorhandene DOM-Blöcke mit unveränderten `id`s in neue Unterseiten verschoben, damit die vorhandenen Module weiterarbeiten; Trail bekommt einen neuen Einstellungs-Schirm, in den die Verbindungsteile aus dem Regionen-Schirm umziehen. Dass ein Kopplungscode auch die Adresse setzt, steht für Trail im Rust-Kern (`core-app`), für Sky in `send.rs`.

**Tech Stack:** Rust 1.90, Python 3 (nur Standardbibliothek) für den Erzeuger, Tauri + TypeScript/Vite (Base), Tauri + JavaScript ohne Bündler (Sky), SwiftUI (Trail).

**Spec:** `docs/superpowers/specs/2026-12-07-ui-runde-design.md` – vor jeder Aufgabe Abschnitt 1 („Grundlage“), „Was nicht passieren darf“ und die Festlegungen lesen. Die Bildentwürfe liegen in `.superpowers/brainstorm/107911-1796645785/content/` (`verbindungen.html` ist für diesen Meilenstein maßgeblich).

## Global Constraints

- Code, Kommentare, Commit-Messages englisch; Texte der Oberflächen deutsch im Stil der vorhandenen (Base in `i18n/de.ts`, Sky in `ui/index.html`/`ui/app.js`, Trail im Swift-Code).
- Workspace-Lints gelten: kein `unwrap()`/`expect()`/`panic!` außerhalb von Tests. Vor jedem Commit: `cargo fmt --all -- --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`; für Base zusätzlich `pnpm --dir apps/base/ui typecheck`. Exit-Status nicht durch Pipes verdecken. Commit-Trailer: `Co-Authored-By: Claude Fable 5.2 <noreply@anthropic.com>`.
- **Dieser Meilenstein ändert Aufbau und Orte, nicht das Aussehen der übrigen Ansichten.** Sky-Instrumente, Sky-Einstellungen unterhalb der zwei neuen Zeilen, Base-Leiste, Tour-Ansicht und Trails Karte/Blatt bleiben, wie sie sind (Meilensteine 2–4).
- **Keine Funktion geht verloren.** Jedes Bedienelement, das umzieht, behält seine `id` (Base, Sky) bzw. seinen `accessibilityIdentifier` (Trail). Die Tabelle „heute → neu“ in jeder App-Aufgabe wird abgehakt.
- **Gespeicherte Werte behalten ihre Schlüssel und Dateien:** Kopplungen, Adressen (`map-source`, `map-server.txt`, `catalog_source`, `server_source`), Konten, `zerogrid.base.view`. Ein Update von `main` verliert nichts.
- Das Format der Codes ändert sich nicht: `zerogrid://pair?v=1&a=<Adresse>&…`, `zerogrid://login?…`, `zerogrid://invite?…`, reine `http(s)://`-Adresse. Server (`apps/server`) und Abgleich (`core-sync`) werden nicht geändert.
- iPhone dunkel bleibt reines Schwarz (`#000000`) mit dünnem Rand; kein Tannengrün als Fläche in Sky und Trail.
- Feste Texte (in allen drei Apps wörtlich gleich, „Touren“ in Sky durch „Flüge“ ersetzt, „Karten und Routen“ in Sky durch „Karten“):
  - Server (Trail/Sky): „Für unterwegs: gleicht Touren mit deinem Konto ab und bietet Karten zum Laden an.“
  - Base zu Hause (Trail/Sky): „Im selben WLAN: lädt Karten und Routen direkt vom Rechner und schickt Touren hin – ohne Server.“
  - Server (Base): „Gleicht Touren ab und stellt Karten für unterwegs bereit.“
  - Geräte im Heimnetz (Base): „Trail und Sky laden Karten und Routen von hier und senden Touren.“
  - Knöpfe: „QR-Code in Base scannen“, „Adresse eingeben“, „Adresse ändern“, „Verbindung aufheben“, „Gerät verbinden“.
  - Status: „● verbunden“, „○ nicht verbunden“, „◐ nur Karten – zum Senden den QR-Code in Base scannen“.
  - Jeder Verweis auf „Karten → Im Heimnetz freigeben“ oder „Gerät koppeln“ heißt neu „Einstellungen → Verbindungen → Gerät verbinden“.
- Das Repository ist öffentlich: keine echten Namen, Adressen, Schlüssel in Tests und Doku (Beispiele `alex`, `kim`, Adressen aus `192.0.2.0/24`).
- Tests und Selbsttests arbeiten nur in Wegwerf-Ordnern, nie in den echten Daten (`/mnt/data_ssd/...`, `data/`, `~/zerogrid-server`). Skys Smoke-Test nur mit `HOME` auf einem leeren Wegwerf-Ordner. Der laufende Server des Nutzers wird nicht angehalten.
- Branch `feature/ui-grundlage` von `main`, PR; pushen nur nach Rückfrage (für die Übergabe an den Mac danach fragen). Die leere Datei `zerogrid-server` im Wurzelordner gehört dem Nutzer und wird nie eingecheckt.
- Trail und Sky für iOS lassen sich auf diesem Rechner nicht bauen. Swift wird hier geschrieben und erst auf dem Mac gebaut und getestet: klar benennen, was nur unter Linux geprüft ist.

## Review Focus

1. **Gerät hat schon eine Adresse, aber keine Kopplung** (bisher nur Karten geladen – nach dem Update der Normalfall bei manchen Geräten). Erwartet: Die Karte „Base zu Hause“ zeigt „◐ nur Karten …“, Karten laden weiter, „QR-Code in Base scannen“ bleibt die Hauptaktion. → Tests in Aufgabe 5 und 6.
2. **Kopplungscode ist abgelaufen oder Base nicht erreichbar.** Erwartet: Fehlermeldung wie heute; Adresse und alte Kopplung bleiben unverändert (die Adresse wird erst nach bestätigter Kopplung gesetzt). → Tests in Aufgabe 3.
3. **Neuer Kopplungscode mit anderer Adresse als der gespeicherten** (Rechner hat eine neue IP, anderer Rechner). Erwartet: Nach der Kopplung gilt die neue Adresse für Karten und Routen; die Regionsliste liest neu. → Tests in Aufgabe 3, 5, 6.
4. **Falscher Code an der falschen Stelle** (Konto-Code unter „Verbindungen“, Kopplungscode unter „Konto“, WLAN- oder Fremdcode). Erwartet: Konto- und Kopplungscode werden an die richtige Stelle weitergereicht und dort verarbeitet; Fremdes wird mit einem Satz abgelehnt, nichts wird gespeichert. → Tests in Aufgabe 5 und 6.
5. **„Gerät verbinden“ in Base bei ausgeschalteter Freigabe.** Erwartet: Der Knopf ist immer da; er schaltet die Freigabe ein (mit dem vorhandenen Warntext zum unverschlüsselten Heimnetz) und zeigt dann den Code. Ohne Heimnetz-Adresse der vorhandene Hinweis statt eines Codes. → Selbsttest in Aufgabe 4.
6. **„Verbindung aufheben“ am Gerät.** Erwartet: Die Kopplung ist weg, die Adresse bleibt, Karten laden weiter, Status „◐ nur Karten …“. → Tests in Aufgabe 5 und 6.
7. **Sky läuft („Start“) oder sendet gerade.** Erwartet: Koppeln und Aufheben sind wie heute gesperrt, mit der vorhandenen Meldung, auch auf der neuen Unterseite. → Aufgabe 5.

---

## Dateien

| Datei | Aufgabe |
|---|---|
| `design/tokens.json`, `design/components.css`, `design/README.md` (neu) | Quelle der Werte und Bausteine |
| `scripts/make-tokens.py`, `scripts/test_make_tokens.py` (neu); `.github/workflows/ci.yml` | Erzeuger, seine Tests, Prüfung in der CI |
| `apps/base/ui/src/design/tokens.css`, `components.css`; `apps/sky/ui/design/tokens.css`, `components.css`; `apps/trail/ZeroGridTrail/Design/Tokens.swift` (erzeugt, eingecheckt) | Ausgaben |
| `crates/core-app/src/transfer/send.rs` und sein Test; `apps/sky/src-tauri/src/send.rs`, `lib.rs` | Kopplungscode setzt die Adresse; ein Scan-Kommando in Sky |
| `apps/base/ui/index.html`, `src/shell.ts`, `main.ts`, `share.ts`, `pairing.ts`, `publish.ts`, `account.ts`, `style.css`, `i18n/de.ts`, `diagnostics.ts`; neu `src/settings.ts` | Base: Übersicht, Unterseite „Verbindungen“ |
| `apps/sky/ui/index.html`, `app.js`, `style.css`; `apps/sky/src-tauri/src/smoke.rs` | Sky: Unterseiten „Konto“ und „Verbindungen“ |
| `apps/trail/ZeroGridTrail/Settings/SettingsScreen.swift`, `ConnectionsView.swift`, `BaseCode.swift`, `Design/Components.swift` (neu); `Regions/RegionsScreen.swift`, `Transfer/PairingSection.swift`, `Map/MapToolbar.swift`, `Account/AccountView.swift`; Tests | Trail |
| `README.md`, `PLAN.md`, `apps/sky/CLAUDE.md`, `docs/superpowers/plans/2026-12-07-uebergabe-ui-grundlage-mac.md` (neu) | Doku, Übergabe |

---

### Task 1: Designwerte aus einer Quelle

**Files:**
- Create: `design/tokens.json`, `scripts/make-tokens.py`, `scripts/test_make_tokens.py`, `design/README.md`
- Create (erzeugt): `apps/base/ui/src/design/tokens.css`, `apps/sky/ui/design/tokens.css`, `apps/trail/ZeroGridTrail/Design/Tokens.swift`
- Modify: `.github/workflows/ci.yml`

**Interfaces:**
- Produces: CSS-Variablen `--zg-ground`, `--zg-surface`, `--zg-tile`, `--zg-tile-border`, `--zg-text`, `--zg-muted`, `--zg-line`, `--zg-accent`, `--zg-on-accent`, `--zg-selected`, `--zg-danger`, `--zg-radius-tile` (12px), `--zg-radius-group` (14px), `--zg-radius-sheet` (20px), `--zg-space-1…4` (4, 8, 12, 16 px), `--zg-font-label` (11px), `--zg-font-body` (14px), `--zg-font-title` (20px). Themen als Selektoren: `:root, [data-zg-theme="light"]`, `[data-zg-theme="oled"]`, `[data-zg-theme="base"]`.
- Produces (Swift): `enum ZG { enum Color { static let ground, surface, tile, tileBorder, text, muted, line, accent, onAccent, selected, danger: SwiftUI.Color } enum Radius { static let tile, group, sheet: CGFloat } enum Space { static let s1, s2, s3, s4: CGFloat } }`. Jede Farbe löst hell/dunkel über `UIColor { traits in … }` auf (dunkel = Thema `oled`).
- Produces: `python3 scripts/make-tokens.py` schreibt alle Ausgaben; `python3 scripts/make-tokens.py --check` endet mit Status 1 und nennt die Datei, wenn eine Ausgabe nicht zur Quelle passt.

`design/tokens.json` hat die Form `{"themes": {"base": {...}, "oled": {...}, "light": {...}}, "radius": {...}, "space": {...}, "font": {...}}`. Werte der Themen aus der Tabelle in Spec 1.1; zusätzlich `onAccent`: `#0b1113` (base, oled), `#ffffff` (light); `tileBorder`: `transparent` (base, light), `#2c3a38` (oled); `selected` in `oled`: `#0f2a22`.

- [ ] **Step 1: Tests schreiben** (`scripts/test_make_tokens.py`, `unittest`):

```python
def test_css_has_every_role_in_every_theme(self):
    css = make_tokens.render_css(TOKENS)
    for theme in ("light", "oled", "base"):
        block = css_block(css, theme)
        for role in ROLES:  # ground … danger, as listed under Interfaces
            self.assertIn(f"--zg-{role}:", block)

def test_oled_surfaces_are_pure_black(self):
    oled = TOKENS["themes"]["oled"]
    self.assertEqual((oled["ground"], oled["surface"], oled["tile"]), ("#000000",) * 3)

def test_text_contrast(self):
    for name, theme in TOKENS["themes"].items():
        for back in ("ground", "surface", "tile"):
            self.assertGreaterEqual(make_tokens.contrast(theme["text"], theme[back]), 7.0, name)
            self.assertGreaterEqual(make_tokens.contrast(theme["muted"], theme[back]), 4.5, name)
        self.assertGreaterEqual(make_tokens.contrast(theme["onAccent"], theme["accent"]), 4.5, name)

def test_swift_names_match_css_roles(self):
    swift = make_tokens.render_swift(TOKENS)
    for name in ("ground", "surface", "tile", "tileBorder", "text", "muted", "line",
                 "accent", "onAccent", "selected", "danger"):
        self.assertIn(f"static let {name}", swift)

def test_check_reports_a_stale_output(self):
    # write outputs into a temp dir, change one byte, expect exit status 1 and the file name
```

- [ ] **Step 2:** `python3 -m unittest scripts/test_make_tokens.py` – schlägt fehl (Modul fehlt).
- [ ] **Step 3: Schreiben.** `make_tokens.py` mit `render_css(tokens) -> str`, `render_swift(tokens) -> str`, `contrast(a: str, b: str) -> float` (WCAG 2), `main(argv)` mit `--check` und `--out-root` (für den Test). Jede Ausgabe beginnt mit einem Kommentar „generated from design/tokens.json by scripts/make-tokens.py – do not edit“. Besteht ein vorgeschlagener heller Wert den Kontrast nicht, den Wert in `tokens.json` anpassen (im Farbton bleiben) und im Commit nennen.
- [ ] **Step 4:** Tests grün; `python3 scripts/make-tokens.py && python3 scripts/make-tokens.py --check` endet mit 0.
- [ ] **Step 5:** CI: in `ci.yml` einen Schritt `python3 -m unittest scripts/test_make_tokens.py && python3 scripts/make-tokens.py --check` ergänzen. `design/README.md`: zehn Zeilen – Quelle, Aufruf, Themen, „Ausgaben nie von Hand ändern“.
- [ ] **Step 6: Commit** – `Add the shared design tokens and their generator`.

### Task 2: Gemeinsame Bausteine für Base und Sky

**Files:**
- Create: `design/components.css`; erzeugt: `apps/base/ui/src/design/components.css`, `apps/sky/ui/design/components.css`
- Modify: `scripts/make-tokens.py`, `scripts/test_make_tokens.py`, `apps/base/ui/src/main.ts`, `apps/base/ui/src/style.css`, `apps/base/ui/index.html`, `apps/sky/ui/index.html`, `apps/sky/ui/app.js`

**Interfaces:**
- Consumes: Variablen `--zg-*` aus Aufgabe 1.
- Produces (Klassen, nur mit `--zg-*` gebaut):
  - `.zg-group` (Liste mit Radius 14) mit optionalem `.zg-group-title` davor;
  - `.zg-row` (Knopf über die ganze Breite: `.zg-row-icon`, `.zg-row-text` mit `.zg-row-title` und `.zg-row-value`, rechts „›“ per `::after`);
  - `.zg-card` (`.zg-card-title`, `.zg-card-text`, `.zg-status` mit `data-state="on" | "partial" | "off" | "error"`, `.zg-card-actions`);
  - `.zg-btn` (`.primary`, `.danger`);
  - `.zg-back` („‹ Einstellungen“);
  - `.zg-tile` (`.zg-tile-label`, `.zg-tile-value`, `.zg-tile-unit`; wird ab Meilenstein 2 benutzt).
- Produces: `make-tokens.py` kopiert `design/components.css` unverändert (mit Erzeugt-Kommentar) in beide Apps; `--check` prüft auch diese Kopien.

- [ ] **Step 1:** Test ergänzen: `test_components_are_copied_and_checked` (Kopie gleich Quelle plus Kopfzeile; veränderte Kopie → `--check` Status 1) und `test_components_use_only_tokens` (in `design/components.css` kommt kein `#`-Farbwert vor). Schlägt fehl.
- [ ] **Step 2:** Schreiben. Base: `import "./design/tokens.css"; import "./design/components.css";` vor `style.css` in `main.ts`; `<html data-zg-theme="base">`; in `style.css` `:root` die vorhandenen Variablen auf die Werte legen (`--panel: var(--zg-surface)`, `--surface: var(--zg-tile)`, `--bg: var(--zg-ground)`, `--text`, `--muted`, `--line`, `--accent`, `--accent-text: var(--zg-on-accent)`, `--selected`, `--danger`) – die Werte sind gleich, das Bild von Base ändert sich nicht. Sky: zwei `<link>` vor `style.css`; `data-zg-theme` folgt dem vorhandenen `data-theme` (`dark` → `oled`, sonst `light`) an derselben Stelle in `app.js`, die `data-theme` setzt. Skys eigene Variablen (`--ink`, `--paper` …) bleiben in diesem Meilenstein unangetastet.
- [ ] **Step 3:** Tests grün; `pnpm --dir apps/base/ui build` grün; Base starten und ansehen: unverändert. Skys Desktop-Selbsttest (wie in `apps/sky/CLAUDE.md` beschrieben, `HOME` auf Wegwerf-Ordner) grün.
- [ ] **Step 4: Commit** – `Add the shared components for Base and Sky`.

### Task 3: Ein Kopplungscode setzt auch die Adresse

**Files:**
- Modify: `crates/core-app/src/transfer/send.rs`; der Integrationstest von `core-app`, der schon gegen eine Test-Base koppelt (dort ergänzen)
- Modify: `apps/sky/src-tauri/src/send.rs`, `apps/sky/src-tauri/src/lib.rs`

**Interfaces:**
- Produces (Kern): `App::pair_with_base(code, device_name)` setzt nach bestätigter Kopplung zusätzlich `set_catalog_source(<Adresse aus dem Code>)`. Signatur und Rückgabe unverändert; `core-ffi` braucht keine Änderung.
- Produces (Sky): Kommando `scan_code() -> Result<ScannedCode, String>` mit

```rust
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct ScannedCode {
    /// "pair", "account" or "map"; `None` when cancelled or failed.
    pub kind: Option<&'static str>,
    pub code: Option<String>,
    pub message: Option<String>,
}
pub fn scanned(scan: QrScan) -> ScannedCode
```

  `kind == "map"` nur, wenn `share::normalise_source` den Text als Adresse annimmt; sonst `kind: None`, `message: "Das ist kein Code von ZeroGrid."`. `pair_base` speichert nach Erfolg `share::save_source(&app, &base.address)`. `scan_pair_code`, `scan_map_source`, das Konto-Scan-Kommando und `only()` entfallen, sobald Aufgabe 5 sie nicht mehr ruft (dort entfernen, hier stehen lassen).

- [ ] **Step 1: Tests schreiben.**

```rust
// core-app, next to the existing pairing test
#[test] fn pairing_sets_the_catalog_source()          // source was "", after Ok == address of the code
#[test] fn pairing_replaces_another_catalog_source()  // source was "http://192.0.2.9:8765/"
#[test] fn failed_pairing_keeps_source_and_pairing()  // expired code: Err(PairExpired), source and paired_base() as before

// apps/sky/src-tauri/src/send.rs
#[test] fn scanned_sorts_the_three_kinds()   // pair / login / invite / "http://192.0.2.1:8765/" -> "pair","account","account","map"
#[test] fn scanned_refuses_foreign_codes()   // "WIFI:S:x;;" -> kind None, message set, code None
#[test] fn scanned_passes_cancel_through()   // QrScan { address: None, message: None } -> all None
```

- [ ] **Step 2:** `cargo test -p core-app` und `cargo test -p vario-app` (Name der Sky-Crate aus ihrer `Cargo.toml`) – schlagen fehl.
- [ ] **Step 3:** Schreiben. Im Kern die Adresse in derselben Form speichern, wie `set_catalog_source` sie heute annimmt. Schlägt nur das Speichern der Adresse fehl, gilt die Kopplung trotzdem: Fehler protokollieren, `Ok` zurückgeben.
- [ ] **Step 4:** Workspace grün, fmt, clippy; `cargo check -p core-app --target aarch64-apple-ios` wie in der CI.
- [ ] **Step 5: Commit** – `Let a pairing code also set the address of Base`.

### Task 4: Base – Einstellungen mit „Konto“ und „Verbindungen“

**Files:**
- Create: `apps/base/ui/src/settings.ts`
- Modify: `apps/base/ui/index.html`, `src/shell.ts`, `main.ts`, `share.ts`, `pairing.ts`, `publish.ts`, `account.ts`, `style.css`, `i18n/de.ts`, `diagnostics.ts`

**Interfaces:**
- Consumes: Klassen aus Aufgabe 2.
- Produces: `Section = ViewName | "account" | "connections"` in `shell.ts`; `Shell.show("connections")` zeigt `#view-connections`, Titel `t("connections.title")` („Verbindungen“), der Leisten-Knopf „Einstellungen“ bleibt gedrückt für `account` und `connections`, gemerkt wird dafür `settings`.
- Produces: `class SettingsOverview { constructor(host: { open(section: "account" | "connections"): void }); setAccount(text: string): void; setConnections(server: ConnectionState, share: ConnectionState): void }` mit `type ConnectionState = { state: "on" | "off" | "error"; text: string }` in `settings.ts`.
- Produces: `PublishPanel.refreshStatus(): Promise<void>` (prüft still, ohne den Knopf zu sperren, wenn Adresse und Schlüssel gesetzt sind).

Heute → neu (alle `id`s bleiben):

| Element | heute | neu |
|---|---|---|
| `#publish-address`, `#publish-key`, `#publish-check`, `#publish-status`, `#account-first` | Karten → Server | Verbindungen → Karte „Server“ |
| `#publish-server-only` | Karten → Server | bleibt in Karten |
| `#share-on`, `#share-autostart`, `#share-port`, `#share-none`, `#share-address-field`, `#share-url`, `#share-url-copy`, `#share-firewall*`, `#pair-open`, `#devices` | Karten → Freigabe | Verbindungen → Karte „Geräte im Heimnetz“ |
| `#share-qr` (QR der reinen Adresse) | Karten → Freigabe | **entfällt** (Spec 1.4); `qr_svg` wird nicht mehr angezeigt |
| `#account-panel` | über das Kontomenü | zusätzlich über Einstellungen → Konto; das Kontomenü bleibt bis Meilenstein 3 |
| `#tools`, `#speech`, `#about` | Einstellungen | bleiben, unter der neuen Übersicht |

- [ ] **Step 1: Selbsttest zuerst** (in `diagnostics.ts`, nach dem Muster der vorhandenen Selbsttests, mit echten Mausereignissen): `settings-connections` –
  1. Klick auf die Leiste „Einstellungen“: die ersten zwei Zeilen heißen „Konto“ und „Verbindungen“;
  2. Klick „Verbindungen“: `#view-connections` sichtbar, genau zwei `.zg-card`, Texte wörtlich aus den Global Constraints;
  3. `#share-qr` gibt es nicht; `#publish-address` und `#share-on` liegen in `#view-connections`, `#region-list` in `#view-maps`;
  4. Freigabe aus, Klick `#pair-open`: Freigabe ist danach an und `#pair-dialog` offen (Review Focus 5);
  5. „‹ Einstellungen“ führt zurück; nach Neuladen öffnet Base „Einstellungen“, nicht „Verbindungen“.
  Laufen lassen: schlägt fehl.
- [ ] **Step 2:** Schreiben. Die Blöcke im HTML verschieben, nicht neu schreiben. `#pair-open` aus `#share-details` herausnehmen (immer sichtbar, Text „Gerät verbinden“); bei ausgeschalteter Freigabe schaltet der Klick sie erst ein und öffnet dann den Dialog; ohne Heimnetz-Adresse zeigt er `share.no_address`. Statuszeilen: Server aus dem Ergebnis von `PublishPanel` (`on`: `publish.connected*`, `error`: `publish.problem.*`, `off`: keine Adresse); Freigabe „● Freigabe an · N Geräte“ / „○ Freigabe aus“. `refreshStatus()` beim Öffnen von „Einstellungen“ und „Verbindungen“ und nach jeder Abgleich-Runde (das vorhandene Ereignis in `sync.ts`). Übersichtszeile „Konto“: der Text von `#account-line`; „Verbindungen“: „● Server  ○ Freigabe“ nach Zustand.
- [ ] **Step 3:** Texte in `de.ts`: neue Schlüssel `connections.*`, `settings.account`, `settings.connections`, `settings.back`; `pair.open` → „Gerät verbinden“, `pair.title` → „Gerät verbinden“, `pair.steps` → „Am Gerät unter Einstellungen → Verbindungen „QR-Code in Base scannen“ antippen. Der Code gilt für ein Gerät und 10 Minuten.“; alle Texte, die „Karten →“ für Freigabe oder Server nennen, umstellen (`grep -n "Karten →\|Im Heimnetz freigeben\|Gerät koppeln" apps/base` darf nur noch Treffer liefern, die stimmen).
- [ ] **Step 4:** `pnpm --dir apps/base/ui typecheck`, Build, der neue und **alle** vorhandenen Selbsttests von Base grün (Freigabe, Koppeln, Veröffentlichen, Konto, Abgleich berühren die verschobenen Blöcke); `cargo test -p zerogrid-base`.
- [ ] **Step 5: Commit** – `Give Base a settings overview with account and connections`.

### Task 5: Sky – Unterseiten „Konto“ und „Verbindungen“

**Files:**
- Modify: `apps/sky/ui/index.html`, `app.js`, `style.css`; `apps/sky/src-tauri/src/send.rs`, `lib.rs`, `smoke.rs`

**Interfaces:**
- Consumes: `scan_code` und `ScannedCode` aus Aufgabe 3; Klassen aus Aufgabe 2.
- Produces (JS): `showSettings(sub)` mit `sub` ∈ `null | "account" | "connections"` (zeigt die Übersicht oder genau eine `<div class="subpage" id="sub-…">`; `showPage("settings")` ruft `showSettings(null)`); `handleScanned(scan)` leitet nach `scan.kind` weiter: `pair` → koppeln (auf „Verbindungen“), `map` → Adresse setzen, `account` → Unterseite „Konto“ öffnen und den Code dort verarbeiten wie heute `account-scan`.

Heute → neu (alle `id`s bleiben, außer den genannten):

| Element | neu |
|---|---|
| Block `#account` samt Inhalt | Unterseite „Konto“. Die Zeile „Konto“ ist immer da; ohne Server zeigt die Unterseite „Zuerst unter Verbindungen den Server eintragen.“, bei einem Server ohne Konten „Dieser Server hat keine Konten.“ |
| `#set-map-server`, `#connect-map-server`, `#server-message` | Karte „Server“; das Feld erscheint über „Adresse eingeben“ / „Adresse ändern“ |
| `#set-map-source`, `#connect-map-source` | Karte „Base zu Hause“, hinter „Adresse eingeben“ |
| `#pair-base` | Karte „Base zu Hause“, Text „QR-Code in Base scannen“, Hauptaktion; ruft `scan_code` |
| `#scan-map-source` | **entfällt** (der eine Scan-Knopf nimmt auch reine Adressen) |
| `#unpair-base` | Karte „Base zu Hause“, Text „Verbindung aufheben“, weiter mit zweitem Tipp |
| `#paired-base`, `#pairing-message` | Statuszeile bzw. Meldung der Karte |
| `#account-scan` | bleibt auf „Konto“, ruft `scan_code` und `handleScanned` |
| Regionen, Offline-Karten und alles darunter | unverändert auf der Einstellungsseite, unter der neuen Gruppe |
| „Flüge“: Knopf `#send-new` im Zustand „Mit Base koppeln“ | öffnet `showPage("settings")` + `showSettings("connections")` |

Status „Base zu Hause“: gekoppelt → „● verbunden · <Adresse>“; nur Adresse → „◐ nur Karten – zum Senden den QR-Code in Base scannen“; nichts → „○ nicht verbunden“. Status „Server“: Adresse gesetzt und Katalog gelesen → „● verbunden · <Adresse>“; `serverError` → „Server nicht erreichbar.“; sonst „○ nicht verbunden“.

- [ ] **Step 1: Smoke-Test zuerst** (`smoke.rs`, nach dem Muster des vorhandenen Kopplungs-Schritts mit `window.smokePairCode`): 
  1. Einstellungen zeigen als erste Gruppe „Konto“, „Verbindungen“;
  2. mit gesetzter Adresse und ohne Kopplung: Status enthält „nur Karten“ (Review Focus 1);
  3. Koppeln über `#pair-base` gegen `share-serve --pair` an einer anderen Adresse als der gesetzten: danach ist `get_map_source` die Adresse aus dem Code und der Status „● verbunden“ (Review Focus 3);
  4. `#unpair-base` zweimal: Status „nur Karten“, `get_map_source` unverändert (Review Focus 6);
  5. `handleScanned({kind: "account", code: <Einladung>})` von „Verbindungen“ aus: Unterseite „Konto“ ist offen und das Code-Feld gefüllt bzw. die Rückfrage sichtbar (Review Focus 4);
  6. während „Start“ läuft: `#pair-base` gesperrt (Review Focus 7).
  Laufen lassen: schlägt fehl.
- [ ] **Step 2:** Schreiben. Unterseiten sind Geschwister der Übersicht innerhalb von `#page-settings`; die Übersicht ist eine `.zg-group` mit zwei `.zg-row` und darunter der bisherige Inhalt. Nach erfolgreichem Koppeln `regionList.source` neu lesen und `refreshRegions()` rufen. Die Zeilenwerte: „Angemeldet als …“ / „Nicht angemeldet“; „● Server  ○ Base“ nach Zustand.
- [ ] **Step 3:** In Rust `scan_pair_code`, `scan_map_source`, das alte Konto-Scan-Kommando, `only()` und ihre Texte entfernen, wenn nichts sie mehr ruft; die Liste der Kommandos in `lib.rs` anpassen. Alle Hilfetexte in `index.html`, die „Gerät koppeln“ oder den alten Ort nennen, umstellen.
- [ ] **Step 4:** `cargo test -p <Sky-Crate>`, Smoke-Test (mit und ohne Konto, `HOME` auf Wegwerf-Ordner) grün; fmt, clippy.
- [ ] **Step 5: Commit** – `Move account and connections in Sky to their own pages`.

### Task 6: Trail – Einstellungen mit „Konto“ und „Verbindungen“

**Files:**
- Create: `apps/trail/ZeroGridTrail/Settings/SettingsScreen.swift`, `Settings/ConnectionsView.swift`, `Settings/BaseCode.swift`, `Design/Components.swift`
- Create: `apps/trail/ZeroGridTrailTests/BaseCodeTests.swift`, `ZeroGridTrailTests/ConnectionStateTests.swift`
- Modify: `Regions/RegionsScreen.swift`, `Regions/RegionsController.swift`, `Transfer/PairingSection.swift`, `Transfer/TransferController.swift`, `Map/MapToolbar.swift`, `Map/MapScreen.swift`, `Account/AccountView.swift`; `ZeroGridTrailUITests/RegionsUITests.swift`, `TransferUITests.swift`

**Interfaces:**
- Consumes: `ZG.Color`, `ZG.Radius`, `ZG.Space` aus Aufgabe 1; der Kern setzt die Adresse beim Koppeln (Aufgabe 3).
- Produces:

```swift
/// What a scanned code is, wherever it was scanned.
enum BaseCode: Equatable {
    case pair(String)      // zerogrid://pair?…
    case account(String)   // zerogrid://login?… or zerogrid://invite?…
    case address(String)   // plain http(s) address, as ShareAddress.accept returns it
    static func classify(_ text: String, isPairCode: (String) -> Bool) -> BaseCode?
}

enum ConnectionState: Equatable {
    case connected(String), mapsOnly(String), none, unreachable(String)
    static func base(source: String, paired: Bool, catalogError: String?) -> ConnectionState
    static func server(source: String, error: String?) -> ConnectionState
    var text: String { get }   // texts from Global Constraints
}

struct SettingsScreen: View   // NavigationStack: rows "Konto" (the existing AccountEntry) and "Verbindungen"
struct ConnectionsView: View  // two ConnectionCard
struct ConnectionCard<Actions: View>: View  // title, text, ConnectionState, actions – in Design/Components.swift
```

- Produces: `RegionsController.reloadSources()` liest `source` und `serverSource` neu aus dem Kern und ruft `refresh()`; `SettingsScreen` wird über `@Published var showingSettings` an `RegionsController` gezeigt (wie `showing`), `openSettings(_ page: SettingsPage?)` mit `enum SettingsPage { case account, connections }`.

Heute → neu (alle `accessibilityIdentifier` bleiben):

| Element | neu |
|---|---|
| `sourceRow` (Adresse, „QR-Code scannen“, „Adresse eingeben“) | Karte „Base zu Hause“: ein Knopf „QR-Code in Base scannen“ (`pair-scan`), „Adresse eingeben“ als Nebenweg |
| `PairingSection` („Mit Base koppeln“, `pair-status`, `pair-remove`) | geht in der Karte „Base zu Hause“ auf; „Kopplung aufheben“ heißt „Verbindung aufheben“, Rückfrage bleibt |
| `serverRow` | Karte „Server“ |
| `AccountEntry` | Zeile „Konto“ in `SettingsScreen` |
| `unreachable`, `serverUnreachable` im Regionen-Schirm | bleiben dort, mit Knopf „Verbindungen öffnen“ (`open-connections`) statt der Adress-Knöpfe |
| Regionen-Schirm ohne Adresse | ein Satz „Noch keine Verbindung. Einstellungen → Verbindungen.“ mit `open-connections` |
| Einstieg | „Einstellungen“ als erster Eintrag im „…“-Menü der Karte (`open-settings`) und in der Leiste des Regionen-Schirms; das „…“-Menü selbst bleibt bis Meilenstein 4 |
| `transfer.wantsPairing` (Sheet aus „An Base senden“) | öffnet `SettingsScreen` auf „Verbindungen“ |

Ein Scan in „Verbindungen“ und in „Konto“ benutzt denselben `ScanSheet` mit `accept: { BaseCode.classify($0, …) != nil ? $0 : nil }`; danach: `.pair` → `transfer.pair(code)`, bei Erfolg `regions.reloadSources()`; `.address` → `regions.setSource`; `.account` → Seite „Konto“ öffnen und den Code an `AccountController` geben wie der heutige Konto-Scan. Ein Kopplungscode, unter „Konto“ gescannt, öffnet „Verbindungen“ und koppelt.

- [ ] **Step 1: Unit-Tests schreiben.**

```swift
// BaseCodeTests
func testPairCode()      // "zerogrid://pair?v=1&a=http://192.0.2.1:8765/&b=x&d=y&k=z" -> .pair
func testAccountCodes()  // login and invite -> .account
func testPlainAddress()  // "http://192.0.2.1:8765/" -> .address
func testForeignCodes()  // "WIFI:S:x;;", "", "https://" -> nil

// ConnectionStateTests
func testBaseStates() {
    XCTAssertEqual(ConnectionState.base(source: "", paired: false, catalogError: nil), .none)
    XCTAssertEqual(ConnectionState.base(source: "http://192.0.2.1:8765/", paired: false, catalogError: nil),
                   .mapsOnly("http://192.0.2.1:8765/"))
    XCTAssertEqual(ConnectionState.base(source: "http://192.0.2.1:8765/", paired: true, catalogError: nil),
                   .connected("http://192.0.2.1:8765/"))
}
func testMapsOnlyText()  // .mapsOnly(…).text == "◐ nur Karten – zum Senden den QR-Code in Base scannen"
func testServerStates()  // "", address, address + error
```

- [ ] **Step 2:** UI-Tests umstellen und ergänzen: der Weg zu `pair-scan`, `pair-status`, `pair-remove` und zur Serveradresse führt über `open-settings` → „Verbindungen“; neu `testSettingsStartWithAccountAndConnections` (die ersten zwei Zeilen), `testUnpairKeepsAddress` (Review Focus 6, mit dem vorhandenen Test-Kern/Mock der Transfer-Tests).
- [ ] **Step 3:** Schreiben. `ConnectionCard` und eine `SettingsRow` (Symbol, Titel, Wert, „›“) in `Design/Components.swift`, nur mit `ZG`-Werten; dunkel folgt `panelBackground` (schwarz mit Rand). Kein anderer Schirm wird in diesem Meilenstein umgefärbt.
- [ ] **Step 4:** Prüfen, was hier geht: `cargo test -p core-ffi`; `grep -rn "Karten → \|Gerät koppeln\|Im Heimnetz freigeben" apps/trail` liefert nur noch stimmige Treffer; jede in der Tabelle genannte Kennung kommt im Code genau einmal vor. **Swift ist damit nicht gebaut** – in der Übergabe (Aufgabe 7) als erster Schritt `apps/trail/scripts/test.sh` auf dem Mac.
- [ ] **Step 5: Commit** – `Add settings with account and connections to Trail`.

### Task 7: Doku, Übergabe an den Mac, anhalten

**Files:**
- Modify: `README.md`, `PLAN.md`, `apps/sky/CLAUDE.md` (Statuszeile), Spec (Abschnitt „Beim Planen von Meilenstein 1 ergänzt“ mit allem, was beim Bauen entschieden wurde)
- Create: `docs/superpowers/plans/2026-12-07-uebergabe-ui-grundlage-mac.md`

- [ ] **Step 1:** Doku nachziehen: wo Konto und Verbindungen liegen, der eine QR-Code, `design/` und der Erzeuger.
- [ ] **Step 2:** Übergabe schreiben, nach dem Muster von `2026-12-06-uebergabe-fluege-mac.md`. Inhalt: Vorbereitung (Base aus dem Branch bauen; kein neuer Server nötig; keine Migration); Bau und Tests von Trail (`scripts/test.sh`) und Sky auf dem Mac, mit dem Hinweis, dass Swift hier ungebaut ist; Prüfliste am Gerät:
  1. Update über einen Stand von `main` mit bestehender Kopplung, Adresse, Serveradresse und Konto: alles noch da, in Trail und Sky;
  2. Gerät mit Adresse ohne Kopplung zeigt „nur Karten“, Karten laden;
  3. „Gerät verbinden“ in Base, Scan in Trail und in Sky: gekoppelt, Adresse gesetzt, Karten und (Trail) Routen sichtbar, Tour bzw. Flug senden geht;
  4. Kopplungscode unter „Konto“ gescannt und Konto-Code unter „Verbindungen“ gescannt: jeweils richtig weitergereicht;
  5. abgelaufener Code: Meldung, nichts verändert;
  6. „Verbindung aufheben“: Karten laden weiter;
  7. Base: Status am Server nach „Schlüssel falsch“ und nach Korrektur; „Gerät verbinden“ bei ausgeschalteter Freigabe;
  8. hell und dunkel in Trail und Sky: neue Seiten lesbar, dunkel schwarz.
- [ ] **Step 3:** Alles grün: `cargo fmt --all -- --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test --workspace`, `python3 scripts/make-tokens.py --check`, Base-Build und Selbsttests, Sky-Smoke-Test.
- [ ] **Step 4: Commit**, dann **anhalten**: dem Nutzer zeigen, was gebaut ist und was nur unter Linux geprüft wurde, und fragen, ob der Branch für den Mac gepusht werden soll. Gemerged wird erst nach der Prüfliste am Gerät.
