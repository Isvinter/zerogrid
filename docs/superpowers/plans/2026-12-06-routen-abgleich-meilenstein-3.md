# Abgleich der Routen (Meilenstein 3): Umsetzungsplan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Gespeicherte Routen sind auf allen Geräten eines Nutzers gleich: Eine in Base geplante Route erscheint in Trail, eine Umbenennung oder Löschung am Handy wandert zurück, und ein leeres Gerät füllt sich nach der Anmeldung von selbst.

**Architecture:** Eine Route ist am Server ein Eintrag der Art `route` (Name, Profil, Distanz, Aufstieg) mit einer Datei `plan` (der gespeicherte Plan, komprimiert). Server und Runde aus Meilenstein 2 kennen keine Arten und bleiben unverändert; neu sind der Inhalt und die Plandatei in `core-sync`, die Zugriffe und Migration 11 in `core-storage` und die Routen im Lager von `core-app`. Die Routen bekommen für den Server eine eigene Spalte `server_rev`, weil `synced_rev` bei Routen schon „von Base übernommen“ bedeutet. Base und Trail zeigen die Routen samt Zeichen und folgen einer Änderung der geladenen Route.

**Tech Stack:** Rust 1.90, `rusqlite` (bundled), `flate2`, `sha2`, `uniffi`, Tauri + TypeScript (Base), SwiftUI (Trail).

**Spec:** `docs/superpowers/specs/2026-12-04-konten-touren-abgleich-design.md` – vor jeder Aufgabe lesen, besonders „Was abgeglichen wird“, „Regeln des Abgleichs“, „Was nicht passieren darf“ und die Liste „Beim Planen von Meilenstein 2 ergänzt“. Dieser Plan setzt nur Meilenstein 3 um. Flüge und Sky (4) gehören nicht dazu.

## Global Constraints

- Code, Kommentare und Commit-Messages englisch; Texte der Oberflächen deutsch, im Stil der vorhandenen (Base in `i18n/de.ts`), mit Einzahl und Mehrzahl nach dem vorhandenen Muster `.one`/`.many`.
- Workspace-Lints gelten: kein `unwrap()`/`expect()`/`panic!` außerhalb von Tests; eigene Fehlertypen mit `thiserror`.
- Vor jedem Commit: `cargo fmt --all -- --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`. Exit-Status nicht durch Pipes verdecken. Commit-Trailer: `Co-Authored-By: Claude Fable 5.2 <noreply@anthropic.com>`.
- **Der Server (`apps/server`) und die Runde (`core-sync/src/round.rs`, `store.rs`, `sync_client.rs`) werden nicht geändert.** Braucht eine Aufgabe dort doch eine Änderung, anhalten und melden.
- `core-sync`, `core-storage` und `core-app` müssen für iOS und Android kompilieren (CI).
- **Übernehmen ist keine Änderung:** Nichts, was der Abgleich in die Datenbank schreibt, erhöht `rev` über `server_rev`. Nach einer Runde ohne Änderungen überträgt eine zweite Runde keinen Eintrag und keine Datei.
- Eine Datei gilt lokal erst als „am Server“, wenn der Server `commit` bestätigt hat; ein geholter Plan gilt erst als vorhanden, wenn seine SHA-256 stimmt und er sich als Plan lesen lässt.
- Ohne Konto arbeitet alles wie heute: Planen, Speichern, Export, die Heimnetz-Freigabe (`routes.json`) und „Vom Desktop übernehmen“ in Trail. Die Freigabe liefert weiter die Routen des angemeldeten Kontos ohne Anmeldung (Nutzer, 2026-12-04).
- Migration 11 von `core-storage` ergänzt nur; freigegebene Migrationen werden nie geändert. Keine vorhandene Zeile ändert ihren Inhalt.
- Feste Werte: Plandatei entpackt höchstens 64 MiB; Art `route`, Rolle `plan`, Format des Inhalts 1; Abgleich-Stufe 2 (`SYNC_LEVEL`).
- Flüge werden weiter nicht abgeglichen.
- Das Repository ist öffentlich: keine echten Namen, Adressen, Schlüssel oder Routen in Tests, Doku und Bildern. Beispielnamen: `alex`, `kim`.
- Tests und Selbsttests arbeiten nur in Wegwerf-Ordnern, nie in den echten Daten (`/mnt/data_ssd/...`, `data/`, `~/zerogrid-server`). Der Testserver des Nutzers läuft aus `target/release/zerogrid-server`: nicht anhalten, nicht ohne Not `--release` darüber bauen.
- Arbeit auf dem Branch `feature/route-sync`, PR; an den markierten Stellen anhalten und zeigen; pushen nur nach Rückfrage. Die leere Datei `zerogrid-server` im Wurzelordner gehört dem Nutzer und wird nie eingecheckt.
- Trail (Swift) lässt sich hier nicht bauen: klar benennen, was nur unter Linux geprüft wurde.

## Review Focus

1. **Route vor langer Zeit am Handy gelöscht, in Base gibt es sie noch** (früher „Vom Desktop übernehmen“, dann gelöscht; beide Geräte gleichen seit Meilenstein 2 ab). Erwartet: Die alte Löschung löscht die Route in Base nicht. Löschungen von Routen, die nie am Server waren, gelten beim ersten Abgleich mit Routen als abgeglichen; die Route kommt aufs Handy zurück. → Tests in Aufgabe 2 und 4.
2. **Die geladene Route ändert sich durch den Abgleich, während sie im Planer offen ist.** Erwartet: „Speichern“ schreibt nie einen alten Plan über den neueren des anderen Geräts. War im Planer nichts geändert und läuft keine Führung, zeigt der Planer den neuen Plan; sonst bleibt, was auf dem Bildschirm ist, und „Speichern“ legt eine neue Route an. → Tests in Aufgabe 4.
3. **Name am Handy geändert, während der neue Plan dieser Route vom anderen Gerät noch nicht hier ist.** Erwartet: Die Umbenennung meldet dem Server nicht den alten Plan zurück; am Ende haben beide den neuen Plan und den neuen Namen. → Tests in Aufgabe 3.
4. **Ein Gerät lernt Routen später als das andere** (Base ist neu, Trail noch aus Meilenstein 2, dann wird Trail aktualisiert). Erwartet: Die Routen, die das alte Trail überlesen hat, kommen nach der Aktualisierung an; nichts wird dabei neu hochgeladen oder doppelt. → Tests in Aufgabe 4.
5. **Plan, den dieses Gerät nicht lesen kann** (beschädigt, oder ein neueres Format des Plans). Erwartet: Die Route mit ihrem bisherigen Plan bleibt benutzbar, eine neue erscheint nicht halb; „Konto“ zeigt einen Eintrag mit Problem; keine Schleife aus Holen und Verwerfen. → Tests in Aufgabe 3.
6. **Uhr des Geräts geht nach oder stand voraus**, wenn eine Route gespeichert, umbenannt oder gelöscht wird. Erwartet wie bei Touren: Eine lokale Änderung ist immer später als der Stand davor; eine Zeit mehr als 24 h voraus wird auf jetzt gestellt und geht hoch. → Tests in Aufgabe 2.

---

## Dateien

| Datei | Aufgabe |
|---|---|
| `crates/core-sync/src/plan_file.rs` (neu), `content.rs`, `items.rs`, `lib.rs` | Inhalt von `route`, Plandatei |
| `crates/core-storage/src/migrations.rs`, `route_sync.rs` (neu), `sync.rs`, `storage.rs`, `scope.rs`, `accounts.rs`, `lib.rs` | Migration 11, Zugriffe für Routen, Zeit einer Änderung, Stufe des Kontos |
| `crates/core-app/src/sync/route.rs` (neu), `sync/entry.rs`, `sync/store.rs`, `sync/files.rs` | Routen im Lager: Entwurf, Übernehmen, Plan hoch und herunter |
| `crates/core-app/src/sync/mod.rs`, `sync/runner.rs`, `routes.rs`, `app.rs` | Stufe und Neuholen, geladene Route, Ereignis für Routen |
| `apps/base/src-tauri/src/sync.rs`, `events.rs`, `commands.rs`, `main.rs`, `selftest.rs` | Ereignis, Kommando, Selbsttest |
| `apps/base/ui/src/route.ts`, `api.ts`, `main.ts`, `account.ts`, `i18n/de.ts`, `sync-selftest.ts` | Liste mit Zeichen, Planer folgt, Texte |
| `crates/core-ffi/src/plan.rs`, `lib.rs`, `sync.rs` | Aufrufe für Trail |
| `apps/trail/ZeroGridTrail/Plan/*`, `Sync/SyncController.swift`, `Core/CoreHost.swift`, `ZeroGridTrailApp.swift` | Liste mit Zeichen, Planer folgt, „Vom Desktop übernehmen“ nur ohne Konto |
| `README.md`, `PLAN.md`, Spec, `docs/superpowers/plans/2026-12-06-uebergabe-routen-mac.md` (neu) | Doku, Übergabe |

---

# Teil A: Kern

### Task 1: `core-sync` – Inhalt einer Route und Plandatei

**Files:**
- Create: `crates/core-sync/src/plan_file.rs`
- Modify: `crates/core-sync/src/items.rs`, `content.rs`, `lib.rs`
- Test: Unit-Tests in `plan_file.rs` und `content.rs`

**Interfaces:**
- Produces:

```rust
// items.rs
pub const KIND_ROUTE: &str = "route";
pub const ROLE_PLAN: &str = "plan";
// content.rs
pub const ROUTE_FORMAT: u32 = 1;
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RouteData { pub name: String,
                       /// The profiles of the route joined by `+`, as stored.
                       pub profile: String,
                       pub distance_m: f64, pub ascent_m: Option<f64>, pub created_at_ms: i64 }
// plan_file.rs
pub const PLAN_FILE_VERSION: u8 = 1;
pub const MAX_PLAN_BYTES: usize = 64 << 20;              // unpacked
pub enum PlanFileError { NotAPlan, Version(u8), Damaged, TooLarge }
/// The stored plan text of a route, byte for byte.
pub fn encode_plan(plan_json: &str) -> Vec<u8>;
pub fn decode_plan(bytes: &[u8]) -> Result<String, PlanFileError>;
```

**Festlegungen:**
- **Plandatei, Version 1:** 4 Bytes `ZGRP`, 1 Byte Version, danach ein zlib-Strom (`flate2`, Stufe 6, Rust-Backend, wie in `points.rs`) über die UTF-8-Bytes des gespeicherten Plantexts, unverändert. Der Text wird nicht gelesen, nicht neu geschrieben und nicht geprüft; dieselbe Zeichenkette ergibt auf jedem Gerät dieselbe Datei.
- `decode_plan` lehnt ab: falsche Kennung → `NotAPlan`; andere Version → `Version(n)`; abgeschnittener Strom, angehängte Bytes oder kein gültiges UTF-8 → `Damaged`; mehr als `MAX_PLAN_BYTES` entpackt → `TooLarge` (beim Entpacken begrenzt, nicht danach).
- Was `points.rs` für Rahmen und Entpacken schon hat, wird gemeinsam benutzt, wenn es sich ohne Änderung des Verhaltens von `points.rs` herauslösen lässt (dessen Test `golden_bytes` bleibt unverändert grün).

- [ ] **Step 1: Tests schreiben**
  - `plan_file.rs`: `round_trip_keeps_every_byte` (leerer Text, `{}`, ein Text mit Umlauten und `\u0000`, ein Text von 3 MiB); `same_text_same_bytes`; `golden_bytes` (der Text `{"format":3,"request":{"waypoints":[]}}` ergibt eine im Test fest eingetragene SHA-256); `refuses_garbage` (Kennung `ZGTP` → `NotAPlan`, Version 2 → `Version(2)`, abgeschnitten → `Damaged`, angehängtes Byte → `Damaged`, ungültiges UTF-8 im Strom → `Damaged`); `refuses_too_large` (ein Strom, der zu `MAX_PLAN_BYTES + 1` Nullen entpackt → `TooLarge`).
  - `content.rs`: `route_data_round_trips` (mit `distance_m = 0.1 + 0.2`, `ascent_m = None`); `unknown_fields_are_ignored` um `RouteData` ergänzen.
- [ ] **Step 2:** `cargo test -p core-sync` – schlägt fehl.
- [ ] **Step 3:** Schreiben. **Step 4:** Tests grün, fmt, clippy.
- [ ] **Step 5:** Commit `Add the route item and the plan file to core-sync`.

### Task 2: `core-storage` – Migration 11 und Zugriffe für Routen

**Files:**
- Create: `crates/core-storage/src/route_sync.rs`
- Modify: `crates/core-storage/src/migrations.rs`, `sync.rs`, `storage.rs`, `scope.rs`, `accounts.rs`, `lib.rs`
- Test: `crates/core-storage/tests/sync_routes.rs` (neu); Ergänzungen in `tests/scope.rs`, `tests/accounts.rs`; Test der Migration in `migrations.rs`; `tests/route_sync.rs` (Übernahme von Base) bleibt unverändert grün

**Interfaces:**
- Consumes: nichts aus Aufgabe 1.
- Produces:

```rust
// sync.rs
pub enum SyncKind { Track, Media, Route }
// route_sync.rs
/// A route as the synchronisation sees it, deleted ones included.
pub struct SyncRoute { pub id: Uuid, pub name: String, pub profile: String, pub distance_m: f64,
                       pub ascent_m: Option<f64>, pub created_at_ms: i64, pub updated_at_ms: i64,
                       pub deleted: bool,
                       /// The plan is stored here; false while it is still to be fetched.
                       pub has_plan: bool }
impl Storage {
    pub fn sync_route(&self, id: Uuid) -> Result<SyncRoute, StorageError>;
    /// The stored plan text of a route, deleted ones included; `None` while it is not here.
    pub fn sync_route_plan(&self, id: Uuid) -> Result<Option<String>, StorageError>;
    /// Takes the server's state if the route's `rev` is still `seen` (`None`: absent). Name, profile,
    /// distance, ascent, times and the deletion; never the plan. Counts as synchronised.
    pub fn put_server_route(&mut self, route: &SyncRoute, seen: Option<i64>) -> Result<PutSynced, StorageError>;
    /// The fetched plan of a route whose `rev` is still `seen`; no change of `rev` or `updated_at`.
    /// `Ok(false)` if the route changed meanwhile.
    pub fn set_server_plan(&mut self, id: Uuid, plan_json: &str, seen: i64) -> Result<bool, StorageError>;
    /// The route has no plan here any more (the server names another one and none was stored before).
    pub fn clear_server_plan(&mut self, id: Uuid) -> Result<(), StorageError>;
    /// Sets the level and, in the same transaction, the cursor to 0 and every deleted route that was
    /// never at the server (`server_rev = 0`) to synchronised. Nothing if the level is reached.
    pub fn raise_sync_level(&mut self, user: Uuid, level: u32) -> Result<bool, StorageError>;
}
// accounts.rs
pub struct AccountRow { /* … */ pub sync_level: u32 }     // 1 unless raised
```

- `sync_changed`, `sync_mark`, `set_synced`, `touch_synced`, `set_sync_problem`, `sync_file`/`put_sync_file`/`delete_sync_file`, `sync_uploads`, `sync_downloads`, `clear_failed_files`, `restamp_future`, `sync_states`, `sync_backlog`, `unsynced`, `purge_owner` gelten danach auch für Routen (Signaturen unverändert).

**Festlegungen:**
- **Migration 11**, nur Ergänzungen:

  ```sql
  -- The `rev` of a route the server has. `synced_rev` of routes means "taken over from the desktop".
  ALTER TABLE routes ADD COLUMN server_rev INTEGER NOT NULL DEFAULT 0;
  -- What this device has learnt to synchronise: 1 tours, 2 also routes.
  ALTER TABLE accounts ADD COLUMN sync_level INTEGER NOT NULL DEFAULT 1;
  ```

  `save_account` schreibt mit `INSERT OR REPLACE` alle Spalten: `sync_level` kommt in `ACCOUNT_COLUMNS` und `AccountRow`, sonst fiele die Stufe bei jedem Speichern des Kontos zurück.
- **Welche Spalte „am Server“ heißt:** bei `tracks` und `track_media` `synced_rev`, bei `routes` `server_rev`. `SyncMark::synced_rev` trägt bei einer Route den Wert von `server_rev`. `synced_rev` und `source_rev` der Routen fasst der Abgleich nie an; `put_synced_route` (Übernahme von Base) und `route_sync` bleiben, wie sie sind, bis auf die Zeit (nächster Punkt).
- **Zeit einer Änderung:** `replace_route`, `rename_route`, `delete_route` und der Zweig „ersetzen“ von `put_synced_route` setzen `updated_at` mit `local_change` (`MAX(jetzt, updated_at + 1)`, `rev + 1`), `delete_route` setzt `deleted_at` auf denselben Wert. Eine von Base übernommene Route ist damit eine lokale Änderung und geht an den Server.
- **Der Plan hier und die Zeile in `sync_files`:** `replace_route` und `put_synced_route` löschen in derselben Transaktion die Zeile `(id, 'plan')`: Der Plan hier ist jetzt der eigene und wird beim nächsten Senden neu gehasht. Umbenennen und Löschen lassen die Zeile stehen.
- **Route ohne Plan:** `put_server_route` legt eine unbekannte Route mit `plan_json = ''` an. `list_routes`, `route_plan` und damit alles, was Routen zeigt oder freigibt, kennen nur Routen mit `plan_json <> ''`: Eine Route erscheint erst, wenn ihr Plan da ist. `has_plan` ist `plan_json <> ''`. `clear_server_plan` setzt `plan_json = ''`. Eine wiederbelebte Route (hier gelöscht, vom Server lebend) bekommt `plan_json = ''` und meldet `PutSynced::Revived`.
- `put_server_route`: `seen` passt nicht → `PutSynced::Changed`, nichts geschrieben; gehört die Kennung einem anderen Besitzer → `StorageError::OtherOwner`; sonst schreiben mit `rev + 1` und `server_rev = rev + 1` (neu: beide 1), `updated_at` und bei einer Löschung `deleted_at` aus dem Stand des Servers. `created_at` einer vorhandenen Route bleibt das frühere von beiden.
- **Was als geändert gilt:** Routen des Besitzers mit `rev > server_rev`, gelöschte eingeschlossen, ohne die mit einem Problem `invalid` oder `missing_file` bei ihrem `rev`. `sync_changed` liefert Tracks, dann Medien, dann Routen.
- `sync_states` enthält zusätzlich jede lebende Route mit Plan oder mit einer Zeile in `sync_files`: `Waiting` bei `rev > server_rev` oder Plan hier und nicht am Server, `Incomplete` bei Plan nicht hier, `Error` bei Problem oder fehlgeschlagener Datei, sonst `Synced` (dieselbe Rangfolge wie bei Touren).
- `unsynced().routes` zählt lebende Routen mit `rev > server_rev` oder einem Plan, der hier und nicht am Server ist (bisher: alle). `sync_backlog` zählt Routen in `entries`, `uploads`, `downloads`, `elsewhere` und `problems` mit.
- `restamp_future` stellt auch geänderte Routen, deren `updated_at` mehr als 24 h voraus ist, auf jetzt (`rev + 1`, `deleted_at` mit).
- `purge_owner` löscht auch die Zeilen in `sync_files` und `sync_problems` der Routen des Besitzers.
- Unter `Scope::Unowned` und `Scope::Nobody` findet keiner der neuen Zugriffe etwas; Schreiben scheitert mit `NoOwner`.
- `sync.rs` hat rund 1180 Zeilen: Die Zugriffe nur für Routen stehen in `route_sync.rs`; was Arten gemeinsam behandeln (`entry_table`, `live_item`, `syncs_item`), wird dort um die Route ergänzt, wo es steht.

- [ ] **Step 1: Tests schreiben**
  - `migrations.rs`: `migration_11_changes_nothing` nach dem Muster des Tests für Migration 10 (Datenbank bei Schema 10 mit je einer Zeile in `routes` – darunter eine von Base übernommene mit `rev = 3, synced_rev = 3, source_rev = 7` – und `accounts`; nach der Migration jede vorhandene Spalte unverändert, `server_rev = 0`, `sync_level = 1`).
  - `tests/accounts.rs`: `saving_an_account_keeps_its_level` (Stufe 2, `save_account` mit geändertem `token` → weiter 2).
  - `tests/sync_routes.rs`: `new_route_is_changed_until_accepted` (`save_route` → in `sync_changed` als `Route`; `set_synced(Route, id, 1)` → nicht mehr; `rename_route` → wieder); `takeover_from_the_desktop_goes_to_the_server` (`put_synced_route` → `synced_rev == rev` wie bisher **und** in `sync_changed`); `taking_is_no_change` (`put_server_route` neu → `sync_changed` leer, `sync_mark` mit `rev == synced_rev`, `list_routes` leer, `has_plan == false`; `set_server_plan` → gelistet, `route_plan` liefert den Text, `sync_changed` weiter leer); `seen_must_match` (`put_server_route` mit altem `seen` → `Changed`, Zeile unverändert; `set_server_plan` mit altem `seen` → `false`); `server_deletion_and_revival` (lebend → gelöscht übernommen: nicht mehr gelistet; danach lebend übernommen → `Revived`, `has_plan == false`); `created_at_keeps_the_earlier` ; `a_local_change_is_later_than_the_state_before` (Route mit `updated_at = 10_000` vom Server übernommen; `rename_route(…, now_ms = 5_000)` → `updated_at == 10_001`; ebenso `delete_route` und `replace_route`) (Review Focus 6); `future_route_is_restamped` (geänderte Route mit `updated_at = jetzt + 25 h` → `restamp_future` stellt sie auf jetzt; eine mit `+ 23 h` bleibt) (Review Focus 6); `own_plan_drops_the_file_row` (Zeile `plan` vorhanden; `rename_route` lässt sie, `replace_route` und `put_synced_route` löschen sie); `raising_the_level` (Konto mit `cursor = 40`; eine gelöschte Route mit `server_rev = 0`, eine gelöschte mit `server_rev = 2, rev = 3`, eine lebende geänderte; `raise_sync_level(user, 2)` → `true`, `cursor == 0`, Stufe 2, nur die erste gilt als abgeglichen; zweiter Aufruf → `false`, `cursor` bleibt, was er inzwischen ist) (Review Focus 1); `states_of_routes` (je ein Fall für `Synced`, `Waiting`, `Incomplete`, `Error`); `unsynced_counts_only_unsent_routes`; `backlog_counts_routes`; `purge_takes_the_rows_of_routes`.
  - `tests/scope.rs`: `routes_of_another_owner_do_not_sync` (für `kim` sind `sync_route`, `sync_mark`, `sync_changed`, `sync_states`, `sync_uploads` von `alex` leer bzw. `NotFound`; `put_server_route` auf eine Kennung von `alex` → `OtherOwner`; unter `Unowned` → `NoOwner`).
- [ ] **Step 2:** `cargo test -p core-storage` – schlägt fehl.
- [ ] **Step 3:** Schreiben. Vorhandene Tests, die die Schemaversion 10 fest nennen, auf 11 anpassen (nur die Zahl); `migration_10…` hält bei 10 an.
- [ ] **Step 4:** `cargo test -p core-storage` und `cargo test -p core-app` grün (der Kern baut noch ohne Routen im Lager: `match` über `SyncKind` in `core-app/src/sync` bekommt für `Route` vorerst den Zweig „nicht bekannt“ wie eine unbekannte Art); fmt, clippy.
- [ ] **Step 5:** Commit `Add migration 11 and the sync access to routes`.

### Task 3: `core-app` – Routen im Lager

**Files:**
- Create: `crates/core-app/src/sync/route.rs`
- Modify: `crates/core-app/src/sync/entry.rs`, `sync/store.rs`, `sync/files.rs`, `sync/mod.rs`
- Test: `crates/core-app/tests/sync_routes.rs` (neu; Hilfen aus `tests/sync_store.rs`, die beide brauchen, nach `tests/common/` ziehen)

**Interfaces:**
- Consumes: `KIND_ROUTE`, `ROLE_PLAN`, `ROUTE_FORMAT`, `RouteData`, `encode_plan`, `decode_plan` (Aufgabe 1); `SyncKind::Route`, `SyncRoute`, `sync_route`, `sync_route_plan`, `put_server_route`, `set_server_plan`, `clear_server_plan` (Aufgabe 2); `crate::routes::check_plan`.
- Produces:

```rust
// sync/route.rs
pub(super) fn draft_route(storage: &mut Storage, id: Uuid, mark: SyncMark) -> Result<Draft, StorageError>;
pub(super) fn take_route(storage: &mut Storage, cx: &Context<'_>, remote: &Item,
                         mark: Option<SyncMark>) -> Result<Taken, StorageError>;
/// The plan file of a route as it is stored; `None` while its plan is not here.
pub(super) fn route_plan_file(storage: &Storage, route: Uuid) -> Result<Option<Vec<u8>>, StorageError>;
// sync/store.rs
impl AppStore {
    /// The routes whose entry or plan this round took, each once; emptied by the call.
    pub(crate) fn take_arrived_routes(&mut self) -> Vec<Uuid>;
}
```

**Festlegungen:**
- **Entwurf (`draft_route`):** `kind = "route"`, kein `parent`, `format = ROUTE_FORMAT`, `updated_at_ms` und `deleted` aus der Zeile; gelöscht: `data = null`, keine Datei. Sonst `RouteData` und eine Datei `plan`: Gibt es eine Zeile `plan`, die **nicht** gehalten ist, wird die genannt (der Plan des Servers ist noch unterwegs; eine Umbenennung nimmt ihn nicht weg – Review Focus 3). Sonst wird der gespeicherte Plan kodiert, gehasht und als gehalten eingetragen (`entry::held_file`), wie bei den Punkten einer Tour. Eine lebende Route ohne Plan und ohne Zeile gibt es nicht; kommt sie doch vor, bekommt sie das Problem `missing_file` und wird ausgelassen.
- **Übernehmen (`take_route`):** unlesbar (`format > ROUTE_FORMAT`, `data` kein `RouteData`, eine SHA nicht lesbar, keine Datei `plan` bei einer lebenden Route) → `entry::not_taken` wie bei Touren (nichts geschrieben, gilt als abgeglichen, `Took::Skipped`). Gelöscht und hier unbekannt → `Skipped`. Sonst `put_server_route` und in derselben Transaktion die Zeile `plan`:
  - dieselbe SHA wie die Zeile → nur `at_server` nachführen;
  - andere SHA oder keine Zeile → Zeile nicht gehalten, `wanted = 1` (Pläne sind klein und werden auf jedem Gerät immer geholt), `failed = 0`. Der bisherige Plan bleibt lesbar stehen, bis der neue da ist (Spec, Ergänzung 14); hatte die Route keinen oder lebt sie wieder auf, bleibt sie ohne Plan;
  - gelöscht → Zeile `plan` löschen.
  Ist der kodierte Plan hier genau die genannte Datei (gleiche SHA und Größe; geprüft nur, wenn keine Zeile besteht und ein Plan hier liegt – der Fall „dieselbe Route auf beiden Geräten vor dem ersten Abgleich“), wird die Zeile als gehalten eingetragen und nichts geholt.
- **Dateien im Lager:** `kind_of`, `kind_of_role` (`plan` → `Route`) und `alive` (eine lebende Route) kennen die Route. `uploads`/`downloads`: `large` ist nur noch die Rolle `file`; Punkte und Pläne gehen immer. `open_file` für `plan`: neu kodieren und nur liefern, wenn die SHA stimmt (wie bei Punkten).
- **Plan angekommen (`downloaded`):** ohne Sperre lesen, `decode_plan`, als JSON lesen und `check_plan`; dann je Zeile `set_server_plan(id, text, rev)` mit dem `rev` von vor dem Lesen und die Zeile auf gehalten. Lässt sich die Datei nicht lesen oder besteht `check_plan` nicht → Zeile `failed = 1`, nichts am Plan geändert (Review Focus 5); „Jetzt abgleichen“ versucht es wie bei jeder fehlgeschlagenen Datei erneut. Hat sich die Route inzwischen geändert (`false`), bleibt die Zeile für die nächste Runde.
- `accepted`, `rejected`, `upload_failed`, `uploaded`, `download_failed` gelten für Routen wie für Touren (über `kind_of`/`kind_of_role`).
- Die Runde merkt sich die Routen, deren Eintrag oder Plan sie übernommen hat (`take_arrived_routes`), getrennt von den Touren.
- Kein Zugriff hält die Sperre der App über das Kodieren oder Hashen eines Plans hinaus, den sie nicht selbst gerade liest; `take`, `changed` und `downloaded` bleiben kurze Aufrufe wie bisher.

- [ ] **Step 1: Tests schreiben** (`tests/sync_routes.rs`; zwei Apps `a` = Trail und `b` = Base desselben Nutzers in Wegwerf-Ordnern, echter Testserver, Runden von Hand wie in `sync_store.rs`; Routen entstehen über `plan_route` mit dem Profil `manual` und `save_planned_route`, das braucht keine Routing-Daten):
  - `route_arrives_with_its_plan` (in `b` gespeichert; Runde `b`, Runde `a` → `a.saved_routes()` nennt sie mit Name, Profil, Distanz; `a.saved_route(id)` liefert denselben Plan – Vergleich der gespeicherten Texte Byte für Byte; `sync_states` beider: `Synced`);
  - `rename_and_delete_travel_back` (`a` benennt um → nach Runden in `b`; `a` löscht → in `b` weg);
  - `taking_does_not_bounce` (nach dem Hin und Her melden zwei weitere Runden je Gerät `Report` ohne gesendete Einträge und ohne Dateien);
  - `later_plan_wins` (`b` und `a` speichern dieselbe Route mit verschiedenen Plänen neu, `a` später → beide haben den Plan von `a`);
  - `rename_while_the_new_plan_is_on_its_way` (`b` speichert einen neuen Plan und schiebt nur den Eintrag hoch – Datei am Server von Hand zurückhalten wie `put_files_at_the_server`; `a` übernimmt den Eintrag, benennt um, Runde; dann kommt die Datei; am Ende beide: neuer Plan, neuer Name) (Review Focus 3);
  - `route_without_its_plan_is_not_listed` (Eintrag am Server, Datei noch nicht: `a.saved_routes()` nennt sie nicht, `sync_backlog().elsewhere == 1`; nach dem Hochladen und einer Runde ist sie da);
  - `old_plan_stays_until_the_new_one_arrives` (wie oben, aber `a` hat die Route schon: `a.saved_route(id)` liefert bis zur Ankunft den alten Plan);
  - `unreadable_plan_is_a_problem_not_a_loop` (Datei am Server, die `decode_plan` ablehnt, und eine, deren Text `check_plan` nicht besteht: Zeile `failed`, `sync_backlog().problems == 1`, die Route behält ihren alten Plan bzw. erscheint nicht; eine zweite Runde fordert die Datei nicht erneut an; nach `sync_now` wird sie wieder versucht) (Review Focus 5);
  - `newer_format_is_left_alone` (Eintrag `route` mit `format = 2` am Server: `a` schreibt nichts; ändert `a` dieselbe Route lokal, endet das nach einer Runde ohne Schleife – wie `stale_entry_of_a_newer_format_does_not_loop`);
  - `deleted_here_renamed_there_comes_back` (`a` löscht, `b` benennt danach um → auf beiden wieder da, mit Plan);
  - `same_route_on_both_before_the_first_sync` (`a` übernimmt die Route über die Freigabe von `b` wie in `tests/route_import.rs`, erst danach melden sich beide an: ein Eintrag, kein Plan wird heruntergeladen, wenn die Pläne gleich sind; sind sie verschieden, gilt der spätere);
  - `takeover_from_the_desktop_with_an_account_goes_up` (`a` angemeldet, `import_route` → nach einer Runde am Server);
  - `store_ignores_who_is_signed_in` um eine Route ergänzen (Runde für `alex`, während `kim` angemeldet ist: die Route landet bei `alex`);
  - `removing_the_account_counts_and_takes_the_routes` (`account_unsynced().routes` zählt nur die nicht gesendete; nach `remove_account_from_device` keine Route, keine Zeile).
- [ ] **Step 2:** `cargo test -p core-app --test sync_routes` – schlägt fehl.
- [ ] **Step 3:** Schreiben.
- [ ] **Step 4:** `cargo test -p core-app` vollständig grün (auch `sync_store`, `sync_runner`, `routes`, `route_import`, `share_content`); fmt, clippy.
- [ ] **Step 5:** Commit `Synchronise saved routes`.

### Task 4: `core-app` – Stufe des Kontos, geladene Route, Ereignis – Ende Teil A

**Files:**
- Modify: `crates/core-app/src/sync/mod.rs`, `sync/store.rs`, `sync/runner.rs`, `routes.rs`, `app.rs` (`AppListener`), `apps/base/src-tauri/src/events.rs` und `crates/core-ffi/src/lib.rs` nur so weit, dass der Workspace baut
- Test: `crates/core-app/tests/sync_routes.rs`, `tests/sync_runner.rs`

**Interfaces:**
- Consumes: `raise_sync_level` (Aufgabe 2), `take_arrived_routes` (Aufgabe 3), `guidance_status`, `Routing::{loaded, planned, set_planned}`, `Shared::plan_changed`.
- Produces:

```rust
// sync/mod.rs
/// What this version synchronises: 1 tours, 2 also routes.
pub(crate) const SYNC_LEVEL: u32 = 2;
// app.rs
pub trait AppListener { /* … */
    /// A round took these routes from the server (changed, new, deleted or their plan arrived).
    /// The planned route may have been replaced: see `App::planned_route` and `App::loaded_route`.
    fn on_sync_routes(&self, _routes: &[Uuid]) {} }
```

**Festlegungen:**
- **Stufe und Neuholen (Review Focus 1 und 4):** `AppStore::before_round` ruft zuerst `raise_sync_level(user, SYNC_LEVEL)`. Das stellt beim ersten Mal den Zeiger auf 0 – die Runde holt alles neu und bekommt so die Routen, die eine ältere Version überlesen hat – und lässt gelöschte Routen, die nie am Server waren, als abgeglichen gelten. Das Neuholen überträgt keine Datei und keinen Eintrag, der schon gleich ist (Test). Die vorhandene Regel für das erste Mal eines Kontos (`mark_unsent_deletions_synced`) bleibt daneben bestehen.
- **Geladene Route (Review Focus 2):** Schreibt der Abgleich einen neuen Plan in die geladene Route (`downloaded`) oder übernimmt er ihre Löschung (`take`), gilt – entschieden unmittelbar vor dem Schreiben, unter derselben Sperre, mit der geschrieben wird:
  - Löschung: `loaded` wird leer, der Plan auf dem Bildschirm bleibt (wie bei `delete_route`).
  - neuer Plan, und der geplante Stand ist der gespeicherte (gleicher `request` wie im bisher gespeicherten Plan) und es läuft keine Führung: Der neue Plan wird der geplante (`set_planned`, danach `plan_changed` ohne gehaltene Sperre).
  - neuer Plan, sonst (im Planer geändert, weniger als zwei Punkte übrig, Führung läuft, alter Plan nicht lesbar): `loaded` wird leer. „Speichern“ legt dann eine neue Route an; die Führung läuft auf ihrem Plan weiter.
  Eine Änderung nur von Name, Profil oder Distanz ändert am Planer nichts.
- **Ereignis:** Nach einer gelungenen Runde meldet der Läufer `on_sync_routes` mit den Routen aus `Report::touched` (Art `route`) und `take_arrived_routes`, jede einmal, nur wenn das Konto der Runde noch das offene ist, ohne gehaltene Sperre und nach `on_sync_tours`. Ohne Routen kein Aufruf.
- `Base` (`events.rs`) und `core-ffi` (`lib.rs`) bekommen in dieser Aufgabe nur den leeren bzw. durchreichenden Rumpf, den der Übersetzer verlangt; ihre Aufgaben sind 5 und 7.

- [ ] **Step 1: Tests schreiben**
  - `sync_routes.rs`: `old_deletion_does_not_reach_the_other_device` (`a` und `b` haben dieselbe Route, beide Konten auf Stufe 1 mit beendeter erster Runde – Stufe im Test über `Storage` gesetzt; `a` hat sie gelöscht, ohne dass Routen je abgeglichen wurden; erste Runden mit Stufe 2 in beiden Reihenfolgen → `b` hat die Route noch, `a` hat sie wieder) (Review Focus 1); `a_device_that_learns_routes_later_gets_them` (`b` schiebt zwei Routen hoch; der Zeiger von `a` wird im Test hinter sie gestellt, Stufe 1; Runde `a` → beide Routen da, Stufe 2, und der `Report` nennt keinen gesendeten Eintrag und keine hochgeladene Datei für die Touren von `a`) (Review Focus 4); `raising_the_level_happens_once` (zweite Runde: Zeiger bleibt hinten);
  - `sync_routes.rs`, geladene Route: `unedited_loaded_route_follows` (`a` lädt die Route; `b` speichert einen anderen Plan; nach den Runden ist `a.planned_route()` der neue Plan und `a.loaded_route() == Some(id)`); `edited_loaded_route_is_detached` (`a` lädt, plant einen Punkt dazu, ohne zu speichern; neuer Plan von `b` kommt → `a.planned_route()` unverändert, `a.loaded_route() == None`, `a.save_planned_route("x")` legt eine zweite Route an, die von `b` bleibt mit dem Plan von `b`) (Review Focus 2); `guided_route_is_detached` (Führung läuft auf der geladenen Route: Plan und `guidance_status()` unverändert, `loaded_route() == None`); `loaded_route_deleted_elsewhere` (`loaded_route() == None`, `planned_route()` bleibt); `rename_elsewhere_leaves_the_planner_alone`.
  - `sync_runner.rs`: `routes_are_told_after_a_round` (Lauscher zählt: genau ein `on_sync_routes` mit der Kennung, als die Route samt Plan ankam; keiner in einer Runde ohne Routen; keiner, wenn inzwischen `kim` angemeldet ist).
- [ ] **Step 2:** Tests schlagen fehl. **Step 3:** Schreiben.
- [ ] **Step 4:** `cargo test --workspace` grün; fmt, clippy.
- [ ] **Step 5:** Commit `Follow synced routes in the planner and tell the app`.

---

# Teil B: Base

### Task 5: Base – Routen erscheinen, Zeichen, Planer folgt

**Files:**
- Modify: `apps/base/src-tauri/src/sync.rs`, `events.rs`, `commands.rs`, `main.rs`, `selftest.rs`; `apps/base/ui/src/route.ts`, `api.ts`, `main.ts`, `account.ts`, `i18n/de.ts`, `sync-selftest.ts`

**Interfaces:**
- Consumes: `on_sync_routes`, `App::planned_route`, `App::loaded_route`, `App::sync_states` (enthält Routen).
- Produces:
  - Ereignis `sync:routes` mit `{ "routes": [<uuid>, …] }` (Konstante `ROUTES_EVENT` neben `TOURS_EVENT`); `events.onSyncRoutes(handler)` in `api.ts`.
  - Kommando `route_planned() -> Option<{ id: Option<Uuid>, plan: RoutePlan }>`: der geplante Stand des Kerns (`for_display(DISPLAY_SAMPLES)`) und die geladene Route; `api.routePlanned()`.

**Festlegungen:**
- **Liste:** Bei `sync:routes` liest der Abschnitt „Planen“ seine Liste neu, ohne die Auswahl oder ein offenes Namensfeld zu stören; Ereignisse werden nacheinander abgearbeitet wie `syncedTours` in `main.ts`. Mit offenem Konto zeigt jede Route das Zeichen ihres Standes (`syncBadge` aus `sync.ts`, Zustände aus `api.syncStates()`, ein Aufruf je Lesen der Liste); ohne Konto kein Zeichen.
- **Planer:** Nennt das Ereignis die Route, die der Planer geladen hat, fragt er `route_planned`: Ist sie dort weiter geladen, zeigt er den Plan des Kerns (derselbe Weg wie nach `route_load`); ist dort keine mehr geladen, vergisst er nur, dass seine Route gespeichert ist – Wegpunkte und Linie bleiben, „Speichern“ legt neu an – und zeigt einmal den Hinweis `route.changed_elsewhere`.
- **Texte** (`de.ts`): `route.changed_elsewhere`: „Diese Route wurde auf einem anderen Gerät geändert. „Speichern“ legt deine Fassung als neue Route an.“; `route.deleted_elsewhere`: „Diese Route wurde auf einem anderen Gerät gelöscht.“ (wenn die geladene Route aus der Liste verschwunden ist). `account.remove.routes.one`/`.many` verlieren den Zusatz „(wird noch nicht abgeglichen)“: „{n} Route“ / „{n} Routen“. Die Zeilen des Rückstands („{n} Änderung wird hochgeladen“ …) gelten unverändert auch für Routen.
- **Selbsttest** (`OUTDOOR_SELFTEST_SYNC`, mit echten Maus- und Tastatureingaben, zweites Gerät wie bisher im selben Prozess): das zweite Gerät speichert eine Route → sie erscheint in Base in der Liste, ohne dass der Abschnitt gewechselt wird, mit dem Zeichen „Am Server“; in Base per Klick laden, das zweite Gerät speichert einen anderen Plan → die Distanz im Planer ist die neue; in Base einen Wegpunkt per Klick auf die Karte dazusetzen, das zweite Gerät speichert noch einmal → der Hinweis `route.changed_elsewhere` steht da, die Wegpunkte sind unverändert; in Base per Klick löschen → am zweiten Gerät weg. Der Bericht nennt keine Zugänge.

- [ ] **Step 1:** Rust: Ereignis und Kommando, `cargo test -p zerogrid-base` grün.
- [ ] **Step 2:** Oberfläche schreiben; `npm run build` in `apps/base/ui` ohne Fehler.
- [ ] **Step 3:** Selbsttest ergänzen und laufen lassen, wie der vorhandene Sync-Selbsttest gestartet wird (Wegwerf-Ordner, eigener Port für Server und Freigabe; läuft die Base des Nutzers, einen anderen Freigabe-Port nehmen). Erwartet: alle Schritte `ok`, auch die bisherigen.
- [ ] **Step 4:** `cargo test --workspace`, fmt, clippy.
- [ ] **Step 5:** Commit `Show synced routes in Base`.
- [ ] **Step 6: Anhalten und zeigen.** Dem Nutzer zeigen: Routenliste mit Zeichen, was der Planer bei einer Änderung von außen tut, die zwei neuen Texte. Auf seine Freigabe warten, bevor Trail beginnt.

---

# Teil C: Trail

### Task 6: `core-ffi` – Aufrufe für Trail

**Files:**
- Modify: `crates/core-ffi/src/plan.rs`, `lib.rs`, `sync.rs`; die Test-Lauscher in `account.rs`, `search.rs` und `tests/*.rs`
- Test: `crates/core-ffi/tests/plan.rs`

**Interfaces:**
- Consumes: `on_sync_routes`, `App::planned_route`, `App::sync_states`.
- Produces:

```rust
pub trait CoreListener { /* … */
    /// A round took these routes from the server. Called without any lock held.
    fn on_routes_changed(&self, routes: Vec<String>); }
pub struct SavedRoute { /* … */
    /// Its synchronisation: empty without an account, else `synced`, `waiting`, `incomplete` or `error`.
    pub sync: String }
impl CoreApp {
    /// The planned route as the core has it; `None` if there is none.
    pub fn planned_route(&self) -> Option<PlanResult>;
}
```

**Festlegungen:**
- `saved_routes`, `save_route` und `save_route_as_new` füllen `sync` aus einem Aufruf von `sync_states` je Liste; scheitert der, bleibt `sync` leer (wie bei `TrackSummary`).
- `UnsyncedInfo.routes` kommt unverändert aus `Unsynced` und zählt jetzt nur noch nicht gesendete Routen; der Kommentar dort wird angepasst.
- Swift bricht an genau einer Stelle, bis Aufgabe 7 fertig ist: `CoreHost` erfüllt `CoreListener` nicht mehr. Im Bericht nennen.

- [ ] **Step 1: Tests schreiben** (`tests/plan.rs`): `saved_routes_tell_their_sync_state` (ohne Konto leer; mit Konto und Testserver nach einer Runde `synced`, nach `rename_route` `waiting`); `planned_route_is_what_the_core_plans` (`None` am Anfang, nach `load_route` derselbe `PlanResult`); `routes_changed_reaches_the_listener` (Lauscher sammelt die Kennungen als Text).
- [ ] **Step 2:** schlagen fehl. **Step 3:** Schreiben.
- [ ] **Step 4:** `cargo test -p core-ffi` grün; Bindings wie in Meilenstein 2 aus dem Linux-Bau in den Scratch-Ordner erzeugen und prüfen, dass `onRoutesChanged`, `plannedRoute` und `SavedRoute.sync` darin stehen; fmt, clippy.
- [ ] **Step 5:** Commit `Hand synced routes to Trail`.

### Task 7: Trail (Swift), Doku und Übergabe

**Files:**
- Modify: `apps/trail/ZeroGridTrail/Core/CoreHost.swift`, `Sync/SyncController.swift`, `ZeroGridTrailApp.swift`, `Plan/PlanController.swift`, `Plan/RoutesList.swift`, `Plan/PlanSheet.swift`
- Modify: `README.md`, `PLAN.md`, `docs/superpowers/specs/2026-12-04-konten-touren-abgleich-design.md`
- Create: `docs/superpowers/plans/2026-12-06-uebergabe-routen-mac.md`

**Interfaces:**
- Consumes: `onRoutesChanged`, `plannedRoute()`, `loadedRouteId()`, `SavedRoute.sync` (Aufgabe 6); `AccountController` (ob ein Konto angemeldet ist).

**Festlegungen:**
- `CoreHost.onRoutesChanged` reicht die Kennungen auf dem Hauptthread an `SyncController.onRoutesChanged` weiter (derselbe Weg wie `onToursChanged`); `ZeroGridTrailApp` verbindet das mit `PlanController.routesSynced(_:)`.
- `PlanController.routesSynced(ids)`: liest `savedRoutes()` und `loadedRouteId()` neu (nicht auf dem Hauptthread, wie `store`). Nennen die Kennungen die bisher geladene Route: Ist sie im Kern weiter geladen, wird `plannedRoute()` gezeigt (`show(loaded:)`); ist dort keine mehr geladen, wird `loaded` leer und der Hinweis gezeigt – „Diese Route wurde auf einem anderen Gerät geändert. „Speichern“ legt deine Fassung als neue Route an.“ bzw., wenn sie aus der Liste verschwunden ist, „Diese Route wurde auf einem anderen Gerät gelöscht.“ Wegpunkte, Linie und eine laufende Führung bleiben unberührt.
- `RoutesList`: jede Zeile zeigt das Zeichen ihres Standes wie eine Zeile in `TracksList` (dieselbe Ansicht und dieselben Texte für VoiceOver); bei leerem `sync` keines. „Vom Desktop übernehmen“ steht nur da, solange kein Konto auf dem Gerät ist (Spec, Abschnitt Trail); nach „Abmelden → Behalten“ bleibt das Konto auf dem Gerät und der Knopf weg.
- Kein neuer Text im Abschnitt „Konto“: Die Zeilen des Rückstands gelten auch für Routen.
- Swift lässt sich hier nicht bauen: Typprüfung der Controller gegen die erzeugten Bindings bzw. Stellvertreter-Module und Parsen der Views wie in Meilenstein 2; im Bericht genau nennen, was geprüft ist.
- **Spec ergänzen**, neuer Abschnitt „Beim Planen von Meilenstein 3 ergänzt (2026-12-06)“ mit den Festlegungen aus der Liste am Ende dieses Plans; in der Tabelle der Arten bei `route`: „Plan immer als Datei `plan`“.
- **README/PLAN:** Abschnitt „Konten“ bzw. 8.2: Routen werden abgeglichen; „Vom Desktop übernehmen“ gibt es in Trail nur ohne Konto; kein neues Serverprogramm nötig, aber Base und Trail müssen beide neu sein, damit Routen wandern.
- **Übergabe** (`2026-12-06-uebergabe-routen-mac.md`, Aufbau wie `2026-12-05-uebergabe-abgleich-mac.md`): Vorbereitung (Sicherung von `~/zerogrid-server` und Bases Datenordner, **oder** Test mit Kopien wie beim letzten Mal; Base aus dem Branch bauen; Server bleibt, wie er ist) und diese Prüfungen:
  1. Bauen auf dem Mac; was der Übersetzer meldet, zurückgeben.
  2. Nach dem ersten Start und einer Runde stehen alle Routen aus Base in Trail, jede einmal, mit Zeichen „am Server“; in Base stehen alle Routen aus Trail.
  3. Eine Route, die früher in Trail gelöscht wurde und in Base noch besteht, ist in Base weiter da und in Trail wieder da.
  4. In Base eine neue Route speichern → erscheint in Trail innerhalb von etwa einer Minute, lässt sich laden und führen.
  5. In Trail umbenennen → neuer Name in Base; in Trail löschen → in Base weg (nach dem Wechsel in „Planen“ oder von selbst).
  6. In Trail eine Route planen und speichern → in Base da, Plan gleich (Distanz, Höhenmeter, Etappen).
  7. Route in Trail geladen, nichts geändert; in Base anders speichern → Trail zeigt den neuen Verlauf.
  8. Route in Trail geladen und einen Punkt verschoben; in Base anders speichern → Hinweis in Trail, „Speichern“ legt eine zweite Route an, die aus Base ist unverändert.
  9. Führung läuft auf einer Route; in Base diese Route anders speichern → die Führung läuft unverändert weiter.
  10. „Vom Desktop übernehmen“ fehlt, solange ein Konto auf dem Gerät ist, auch nach „Abmelden → Behalten“; nach „Abmelden → Vom iPhone löschen“ ist es wieder da.
  11. Flugmodus: Route umbenennen, Zeichen „wird hochgeladen“; Flugmodus aus → „am Server“.
  12. „Konto entfernen“ in Trail nennt Routen nur, wenn welche nicht am Server sind.

- [ ] **Step 1:** Swift schreiben; prüfen, so weit es hier geht.
- [ ] **Step 2:** Spec, README, PLAN ergänzen; Übergabe schreiben.
- [ ] **Step 3:** `cargo test --workspace`, fmt, clippy (unverändert grün).
- [ ] **Step 4:** Commit `Show synced routes in Trail` und Commit `Document the route sync and the Mac handover`.
- [ ] **Step 5: Anhalten und zeigen.** Branch-Review über den ganzen Branch, dann dem Nutzer die Übergabe geben. Kein Merge vor seinem Test auf Mac und iPhone; pushen und PR nur nach Rückfrage.

---

## Festlegungen von Claude zum Gegenlesen

1. **Der Plan einer Route geht immer als Datei** (`plan`, komprimiert), nie im Inhalt des Eintrags. Ein Plan mit Linie und Höhenprofil ist für eine lange Route größer als die 256 KiB, die ein Inhalt haben darf; ein Weg statt zweier.
2. **Eine Route erscheint auf einem anderen Gerät erst, wenn ihr Plan dort angekommen ist** – nicht vorher als Zeile ohne Plan. Pläne sind klein und gehen immer, auch über Mobilfunk.
3. **Ändert der Abgleich die Route, die gerade im Planer geladen ist:** ungeändert und ohne laufende Führung zeigt der Planer den neuen Plan; sonst bleibt der Bildschirm, wie er ist, und „Speichern“ legt eine neue Route an (mit Hinweis). So überschreibt ein alter Plan nie den neueren.
4. **Löschungen von Routen, die nie am Server waren, werden beim ersten Abgleich mit Routen nicht gesendet.** Eine Route, die am Handy früher gelöscht wurde und in Base noch steht, kommt aufs Handy zurück und muss dort noch einmal gelöscht werden (dieselbe Regel wie bei den Touren, Ergänzung 13).
5. **„Vom Desktop übernehmen“ verschwindet in Trail, solange ein Konto auf dem Gerät ist.** Der Kern kann es weiter; eine so übernommene Route ginge als lokale Änderung an den Server.
6. **Routen bekommen eine eigene Spalte `server_rev`** für den Stand am Server; `synced_rev` behält bei Routen seine Bedeutung „von Base übernommen“. Die Migration ändert so keine vorhandene Zeile.
7. **Beim ersten Start der neuen Version holt jedes Gerät einmal alles neu** (Zeiger auf 0), damit Routen ankommen, die eine ältere Version überlesen hat. Das kostet eine Runde mit allen Einträgen, lädt aber keine Datei neu.
8. **Base bekommt kein Umbenennen von Routen**; das gibt es dort heute nicht, und es gehört in die Runde für die Oberflächen.
9. **Der Server bleibt unverändert**; er muss für diesen Meilenstein nicht neu gebaut oder neu gestartet werden.
10. **Ein Plan, den ein Gerät nicht lesen kann, zählt dort als „Eintrag mit Problem“** und wird nicht übernommen; die Route behält dort ihren alten Plan.
