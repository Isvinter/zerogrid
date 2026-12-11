# Packlisten, Meilenstein 3: Abgleich – Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Gegenstände, Module und Packlisten eines Kontos gleichen sich über den Server zwischen den Geräten ab, wie Routen: je Eintrag gewinnt die spätere Änderung, Löschen wandert mit, getrennte Konten bleiben getrennt.

**Architecture:** Drei neue Arten im vorhandenen Abgleich (`gear`, `pack_module`, `pack_list` mit der Route als `parent`), ohne Dateien: der ganze Inhalt steht in `Item.data`. `core-storage` bekommt die drei Arten in `SyncKind` samt Lesen/Schreiben des Server-Stands, `core-app` baut daraus die Einträge (`sync/pack.rs`) und nimmt die des Servers an, `core-sync` nur Konstanten und Datenformen. Der Server bleibt unverändert und wird nicht neu ausgerollt. Base liest offene Seiten nach einer Runde neu.

**Tech Stack:** Rust (rusqlite, serde), der Testserver aus `apps/server` in den Tests von `core-app` (`tests/common/sync.rs`, `World`), Tauri 2, TypeScript.

**Spec:** `docs/superpowers/specs/2026-12-11-packlisten-design.md`, Abschnitt „Speichern und Abgleich“ und „Was auf keinen Fall passieren darf“. Vorbild im Code ist der Abgleich der Routen: `crates/core-storage/src/route_sync.rs`, `crates/core-app/src/sync/route.rs`, `crates/core-app/tests/sync_routes.rs`.

## Global Constraints

- Branch `feature/packlisten-3`; nach diesem Meilenstein anhalten und dem Nutzer zeigen, nicht pushen ohne Nachfrage.
- Lints des Workspace: kein `unwrap`, `expect`, `panic` außerhalb von Tests; `cargo clippy --workspace --all-targets -- -D warnings` und `cargo fmt --check` grün.
- Code und Kommentare Englisch; UI-Texte Deutsch, nur in `apps/base/ui/src/i18n/de.ts`.
- Der Server (`apps/server`) wird nicht geändert. Seine Regeln gelten: eine Kennung hat für immer eine Art; ein Eintrag mit `parent` wird mit `unknown_parent` abgelehnt, solange der Server den Elternteil nicht kennt (ein gelöschter Elternteil zählt als bekannt); `data` höchstens 256 KiB.
- Arten und Formate: `KIND_GEAR = "gear"`, `KIND_PACK_MODULE = "pack_module"`, `KIND_PACK_LIST = "pack_list"`; `GEAR_FORMAT = 1`, `PACK_MODULE_FORMAT = 1`, `PACK_LIST_FORMAT = 1`. `SYNC_LEVEL` wird 4.
- Kein Schemawechsel: die Tabellen `gear`, `pack_modules`, `pack_lists` haben `rev`, `server_rev`, `deleted_at` seit Schema 14. „Geändert“ heißt `rev > server_rev`.
- Sendereihenfolge einer Runde: wie bisher, danach `gear`, dann `pack_module`, dann `pack_list` (Routen stehen davor, also Eltern vor Kindern).
- Konflikte löst die vorhandene Runde (`core-sync/src/round.rs`): je Eintrag gewinnt die spätere Änderung. Nichts daran ändern.
- Reihenfolge der Ankunft ist egal: Eine Liste, deren Route (noch) nicht hier ist, wird gespeichert und erscheint, sobald die Route da ist. Unbekannte Gegenstände in Modulen und Listen bleiben stehen und werden beim Zusammenstellen übersprungen.
- Wo immer eine Route gelöscht wird (von Hand, vom Server übernommen), wird ihre lebende Packliste in derselben Transaktion als lokale Änderung gelöscht (`deleted_at`, `rev + 1`). Eine gelöschte Liste, die nie am Server war (`server_rev = 0`), wird nie gesendet und nie gezählt.
- Ein Eintrag des Servers, den diese Version nicht lesen kann (Format größer als bekannt, Daten ungültig, bei einer Liste Kennung ≠ `pack_list_id(parent)`), wird nicht übernommen: `entry::not_taken`, wie bei den anderen Arten. Nichts wird gelöscht.
- Je Konto: alles über `Scope`; ohne Konto (`Unowned`) wird nichts abgeglichen. Einträge eines anderen Besitzers unter derselben Kennung: `StorageError::OtherOwner`, nichts geschrieben.
- Die UniFFI-Schnittstelle (`crates/core-ffi`, Swift) ändert sich in diesem Meilenstein nicht: neue Felder des Kerns werden dort nicht weitergereicht, neue Methoden von `Listener` haben eine leere Vorgabe. `cargo check -p core-ffi` bleibt grün. Trail gleicht die drei Arten damit ab dem nächsten Bau stumm mit ab; die Oberfläche folgt in Meilenstein 4.
- Der unversionierte Ordner `zerogrid-server` im Wurzelverzeichnis gehört nicht dazu: nie hinzufügen, ändern oder löschen; Dateien beim `git add` einzeln nennen.
- Temporäre Worktrees brauchen ein eigenes `CARGO_TARGET_DIR`.
- Commit-Nachrichten Englisch, am Ende die `Co-Authored-By`-Zeile des Modells, das den Commit schreibt.

## Review Focus

1. Gerät, das schon Ausrüstung hat, meldet sich an bzw. bekommt diese Version (Stufe 3 → 4): alles Vorhandene geht einmal hoch; vor der Stufe gelöschte, nie gesendete Einträge gehen nicht hoch und löschen nichts auf anderen Geräten (Test in Aufgabe 1 und 2).
2. Liste kommt vor ihrer Route an (anderes Gerät, Seitenumbruch der Änderungen) → gespeichert, unsichtbar, erscheint mit der Route; nichts wird verworfen (Test in Aufgabe 2).
3. Route wird auf Gerät A gelöscht, auf Gerät B hat sie eine Liste mit ungesendeten Haken → nach dem Abgleich ist die Liste auf B gelöscht, kein Eintrag bleibt für immer „zu senden“, kein Fehler in Schleife (Test in Aufgabe 2).
4. Dasselbe Modul ohne Netz auf zwei Geräten geändert → eine Fassung gewinnt ganz, auf beiden Geräten dieselbe; dasselbe für die Haken einer Liste (Test in Aufgabe 2).
5. Zwei Geräte legen ohne Netz für dieselbe Route eine Liste an → derselbe Eintrag (abgeleitete Kennung), kein `invalid` vom Server (Test in Aufgabe 2).
6. Zwei Konten auf einem Gerät → keines sieht oder sendet Ausrüstung, Module, Listen des anderen (Test in Aufgabe 2).
7. Ein Gegenstand wird auf dem anderen Gerät gelöscht, während hier seine Packliste oder das Hinzufügen-Feld offen ist → die Seite liest nach der Runde neu, kein stiller Rauswurf, keine veraltete Auswahl (Aufgabe 3).

---

### Task 1: Die drei Arten in `core-storage`

**Files:**
- Modify: `crates/core-storage/src/sync.rs`, `crates/core-storage/src/scope.rs`, `crates/core-storage/src/route_sync.rs`, `crates/core-storage/src/storage.rs`, `crates/core-storage/src/lib.rs`
- Create: `crates/core-storage/src/pack_sync.rs`
- Test: `crates/core-storage/tests/pack_sync.rs`; bestehende Tests, die `SyncKind`, `Unsynced` oder die Reihenfolge von `sync_changed` festschreiben, anpassen

**Interfaces:**
- Consumes: `Storage`, `Scope`, `SyncKind`, `SyncMark`, `PutSynced`, `entry_table`, `not_hopeless`, `refuse_foreign`, `atomic`, `local_change`; `GearRow`, `ModuleRow`, `PackListRow`, `pack_list_id` aus `pack.rs`.
- Produces:
  - `SyncKind::{Gear, PackModule, PackList}`; `entry_table` kennt sie (`gear`, `pack_modules`, `pack_lists`, Spalte `server_rev`, Zeit `updated_at`, gelöscht `deleted_at IS NOT NULL`, `scope.syncs("owner")`). Damit gelten `sync_mark`, `set_synced`, `touch_synced` für sie.
  - `pub struct SyncGear { id, name: String, category: String, weight_g: Option<u32>, worn: bool, created_at_ms: i64, updated_at_ms: i64, deleted: bool }`
  - `pub struct SyncPackModule { id, name: String, data_json: String, created_at_ms, updated_at_ms, deleted }`
  - `pub struct SyncPackList { id, route: Uuid, data_json: String, created_at_ms, updated_at_ms, deleted }`
  - `Storage::sync_gear(id) -> Result<SyncGear, StorageError>`, `sync_pack_module(id)`, `sync_pack_list(id)`: auch gelöschte; `NotFound`, wenn der Scope keinen solchen abgleicht.
  - `Storage::put_server_gear(&mut self, gear: &SyncGear, seen: Option<i64>) -> Result<PutSynced, StorageError>`, `put_server_pack_module(...)`, `put_server_pack_list(...)`: Regeln wie `put_server_route` (neu nur bei `(None, None)` mit `rev = 1, server_rev = 1` und dem Besitzer des Scopes; vorhanden nur bei `rev == seen`, dann `rev = rev + 1, server_rev = rev + 1`, `created_at = MIN(created_at, …)`, `updated_at` und `deleted_at` vom Server; sonst `PutSynced::Changed`; `OtherOwner` über `refuse_foreign`; `NoOwner` ohne Konto). Nie `Revived`: ein wiederbelebter Eintrag ist `Done`. `put_server_pack_list` schreibt auch ohne vorhandene Route; ist unter `route` schon eine andere Listen-Kennung gespeichert, `StorageError::Invalid`.
  - `Storage::sync_changed` hängt nach den Routen an: geänderte `gear`, dann `pack_modules` (je `rev > server_rev`, Scope, `not_hopeless`, auch gelöschte mit `server_rev > 0`; gelöschte mit `server_rev = 0` nie), dann `pack_lists`: lebende nur, wenn ihre Route im Scope lebt; gelöschte nur mit `server_rev > 0`. Je nach `updated_at, id`.
  - `Scope::syncs_item` und die Problemzählung in `sync_backlog` kennen die drei Tabellen; `SyncBacklog.entries` zählt, was `sync_changed` senden würde.
  - `Unsynced` bekommt `lists: u64`; `gear`, `modules`, `lists` zählen ab jetzt die lebenden Einträge mit `rev > server_rev` (Listen nur mit lebender Route).
  - `Storage::put_server_route` und `Storage::delete_route`: eine gelöschte Route löscht ihre lebende Liste in derselben Transaktion als lokale Änderung (eine gemeinsame Funktion für beide Wege). Eine wiederbelebte Route lässt die Liste gelöscht.
  - `Storage::raise_sync_level`: beim Erreichen von Stufe 4 (`current < 4 && level >= 4`) für die Einträge von `user`, in derselben Transaktion: gelöschte `gear`, `pack_modules`, `pack_lists` mit `server_rev = 0` gelten als abgeglichen (`server_rev = rev`); lebende Listen, deren Route gelöscht ist, werden als lokale Änderung gelöscht (Aufräumen von Resten aus Meilenstein 2); Listen, deren Route auf diesem Gerät keine Zeile hat, bleiben.
  - `Storage::restamp_future` und `Storage::mark_unsent_deletions_synced` behandeln die drei Tabellen wie Routen (Zeit in der Zukunft: `updated_at = now`, `rev + 1`, `deleted_at` folgt; ungesendete Löschungen vor der ersten Runde eines Kontos gelten als abgeglichen).

- [ ] **Step 1: Tests schreiben** (`tests/pack_sync.rs`, echte SQLite-Datei, zweite Verbindung zum Nachsehen wie in `tests/pack.rs`):
  - `marks_and_changed_cover_the_three_kinds`: je ein neuer Gegenstand, ein Modul, eine Liste an lebender Route → `sync_changed` nennt sie in der Reihenfolge Route, Gear, PackModule, PackList; nach `set_synced` keiner mehr; ohne Konto (`Unowned`) nie.
  - `a_list_waits_for_a_live_route`: Liste geändert, Route gelöscht → nicht in `sync_changed`; gelöschte Liste mit `server_rev > 0` → doch; mit `server_rev = 0` → nicht, und `unsynced().lists == 0`.
  - `server_state_is_taken_only_at_the_seen_rev`: für jede der drei Arten neu (`seen = None`), geändert (`rev == seen` → Inhalt, `rev + 1`, `server_rev == rev`), geändert seit gesehen (`Changed`, nichts geschrieben), gelöscht, wiederbelebt (`Done`).
  - `a_list_is_stored_before_its_route`: `put_server_pack_list` ohne Route → Zeile da; `pack_list(route)` liefert sie erst, wenn die Route lebt.
  - `another_owners_id_is_refused`: `OtherOwner` für alle drei, Zeile unverändert.
  - `a_route_deleted_by_the_server_deletes_its_list`: `put_server_route` mit `deleted` → Liste `deleted_at` gesetzt, `rev + 1`, `server_rev` unverändert; ohne Liste kein Fehler.
  - `level_four_forgets_unsent_deletions_and_sweeps_orphans`: vor der Stufe gelöschter, nie gesendeter Gegenstand → danach nicht in `sync_changed`; lebende Liste einer gelöschten Route → gelöscht; `cursor == 0`; zweiter Aufruf ändert nichts.
  - `unsynced_counts_changed_entries_only`: nach `set_synced` 0, nach einer Änderung 1.
  - `problems_of_the_three_kinds_are_stored_and_counted`: `set_sync_problem` gelingt für alle drei; `invalid` am aktuellen `rev` nimmt den Eintrag aus `sync_changed`, bis er sich ändert.
- [ ] **Step 2: Tests laufen lassen**, erwartet: schlagen fehl (Typen fehlen).
- [ ] **Step 3: Umsetzen** wie unter Produces. Neue Lese- und Schreibfunktionen in `pack_sync.rs`; die drei `put_server_*` teilen sich, was sich teilen lässt.
- [ ] **Step 4:** `cargo test -p core-storage` grün; `cargo check --workspace --all-targets` grün (erschöpfende `match` über `SyncKind` in `core-app` bis Aufgabe 2 mit dem kleinsten Mittel bedienen: die drei Arten sendet und nimmt `core-app` noch nicht, also dort `kind_of` unverändert und in `drafts`/`take` ein Zweig, der sie wie eine nicht gesendete Art behandelt). `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --check`.
- [ ] **Step 5: Commit** „Teach the storage the three packing kinds of the synchronisation“.

### Task 2: Senden und Annehmen in `core-app`, Stufe 4

**Files:**
- Modify: `crates/core-sync/src/items.rs` (Konstanten), `crates/core-sync/src/content.rs` (Datenformen), `crates/core-app/src/sync/mod.rs` (`SYNC_LEVEL`, `mod pack`), `crates/core-app/src/sync/store.rs`, `crates/core-app/src/sync/entry.rs`, `crates/core-app/src/sync/runner.rs`, `crates/core-app/src/app.rs` (`Listener`), `crates/core-app/src/accounts.rs` (falls dort `Unsynced` zusammengesetzt wird), `crates/core-ffi/src/*` nur soweit zum Kompilieren nötig
- Create: `crates/core-app/src/sync/pack.rs`
- Test: `crates/core-app/tests/sync_pack.rs`; Rundlauf der Datenformen als Unit-Tests in `content.rs`

**Interfaces:**
- Consumes: Aufgabe 1; `core_pack::{check_gear, check_module, GearInput, ModuleData, ListData, Category, MODULE_FORMAT, LIST_FORMAT}`; `entry::{Draft, Taken, not_taken, took, skipped_if_refused, atomically, Context}`; `pack_list_id`.
- Produces:
  - `core_sync::items::{KIND_GEAR, KIND_PACK_MODULE, KIND_PACK_LIST}`; `core_sync::content::{GEAR_FORMAT, PACK_MODULE_FORMAT, PACK_LIST_FORMAT}` und
    - `GearData { name: String, category: String, weight_g: Option<u32>, worn: bool, created_at_ms: i64 }`
    - `PackModuleData { name: String, created_at_ms: i64, module: serde_json::Value }` (`module` = das gespeicherte `data_json` als JSON-Wert)
    - `PackListData { created_at_ms: i64, list: serde_json::Value }` (`list` = das gespeicherte `data_json`)
  - `sync/pack.rs`: `draft_gear`, `draft_pack_module`, `draft_pack_list` (`Draft::Ready`; gelöscht: `data` ist `Null`; Liste: `parent = Some(route)`; `Item.format` ist die jeweilige Konstante) und `take_gear`, `take_pack_module`, `take_pack_list` (Signatur wie `route::take_route`).
  - Annehmen prüft vor dem Schreiben: Gegenstand über `check_gear` (unbekannte Kategorie = ungültig); Modul: `module` liest als `ModuleData` mit `format <= MODULE_FORMAT` und besteht `check_module`; Liste: `parent` gesetzt, `id == pack_list_id(parent)`, `list` liest als `ListData` mit `format <= LIST_FORMAT`. Sonst `not_taken`. Gespeichert wird der Text des Servers (`module`/`list` als kompaktes JSON), nicht eine neu geschriebene Fassung.
  - `AppStore::kind_of` kennt die drei Arten in jeder App (nicht an `flights` gebunden); `take` nennt ihre Formate; `entry::draft` verteilt auf `sync/pack.rs`.
  - `SYNC_LEVEL = 4` (Kommentar: „4 also gear, packing modules and lists“).
  - `Listener::on_sync_pack(&self) {}` (leere Vorgabe): nach einer Runde, die mindestens einen Eintrag der drei Arten übernommen hat (`Took::Done`), einmal, ohne gehaltene Sperre, wie `on_sync_routes`. Nimmt eine vom Server gelöschte Route ihre Liste mit, gibt es dafür kein eigenes Signal: `on_sync_routes` meldet die Route.
  - `core-ffi`: `Unsynced.lists` wird nicht weitergereicht (Kommentar „shown by Trail from milestone 4“); keine Änderung an der Schnittstelle.

- [ ] **Step 1: Tests schreiben** (`tests/sync_pack.rs`, `World` aus `tests/common/sync.rs` mit Geräten `a` und `b`, Runden von Hand wie in `sync_routes.rs`; Routen mit Profil `manual`):
  - `gear_modules_and_lists_reach_the_other_device`: `a` legt zwei Gegenstände, ein Modul, eine Route und deren Liste (Haken, ein gestrichener, ein hinzugenommener Gegenstand) an → nach Runde `a`, Runde `b` zeigt `b.pack_overview()` dasselbe und `b.pack_list(route)` dieselbe Liste; `unsynced()` auf beiden 0.
  - `changes_and_deletions_travel`: `b` ändert das Gewicht, `a` löscht das Modul → beide Geräte gleich; die Liste auf `a` überspringt das gelöschte Modul.
  - `the_later_change_wins_whole`: dasselbe Modul auf beiden ohne Runde geändert → nach je zwei Runden auf beiden die spätere Fassung; dasselbe für `set_pack_checked` an derselben Liste.
  - `both_devices_start_a_list_for_the_same_route`: Route abgeglichen, dann ohne Runde auf beiden ein Haken → kein Problem (`sync_backlog().problems == 0`), ein Eintrag, die spätere Fassung.
  - `a_list_arrives_before_its_route`: von Hand mit dem Client des Tests (`upload`/Push wie in `sync_routes.rs`) eine Liste und ihre Route so auf den Server legen, dass `b` die Liste in einer früheren Seite bekommt (oder die Route erst danach hochgeladen wird) → `b` speichert sie, `pack_list` zeigt sie nach der Route.
  - `deleting_a_route_takes_its_list_everywhere`: `b` hat ungesendete Haken, `a` löscht die Route → nach den Runden ist die Liste auf `b` gelöscht, `sync_backlog().entries == 0` auf beiden, weitere Runden senden nichts.
  - `what_existed_before_level_four_goes_up_once`: Gerät mit Ausrüstung auf Stufe 3 (Stufe in der Datenbank zurücksetzen, wie `sync_routes.rs` es für Stufe 2 tut, falls dort vorhanden) → erste Runde sendet alles Lebende, nichts vorher Gelöschtes; `b` bekommt es.
  - `accounts_stay_apart`: zweites Konto auf `a` → sieht und sendet nichts vom ersten; nach dem Zurückwechseln ist alles da.
  - `unreadable_server_entries_are_left_alone`: Einträge von Hand auf den Server: Gegenstand mit `format` 2, Modul mit ungültigen Daten, Liste mit Kennung ≠ `pack_list_id(parent)` (unter neuer Kennung) → `Took::Skipped`, lokal nichts geändert, keine Schleife (zweite Runde sendet nichts).
  - `the_listener_hears_of_taken_pack_entries`: `on_sync_pack` einmal nach einer Runde mit Übernahme, nicht nach einer Runde ohne.
- [ ] **Step 2: Tests laufen lassen**, erwartet: schlagen fehl.
- [ ] **Step 3: Umsetzen.**
- [ ] **Step 4:** `cargo test -p core-sync -p core-app` grün (auch die bestehenden Abgleich-Tests: Reihenfolge und Zähler dürfen sich für Touren, Routen, Flüge nicht ändern); `cargo check -p core-ffi`; clippy, fmt.
- [ ] **Step 5: Commit** „Synchronise gear, packing modules and packing lists“.

### Task 3: Base, Selbsttest, Dokumentation, Gesamtprüfung

**Files:**
- Modify: `apps/base/src-tauri/src/events.rs`, `apps/base/src-tauri/src/sync.rs` (Ereignis), `apps/base/ui/src/main.ts`, `apps/base/ui/src/gear-view.ts`, `apps/base/ui/src/pack-list.ts`, `apps/base/ui/src/pack-list-items.ts`, `apps/base/ui/src/api.ts` (`Unsynced.lists`), `apps/base/ui/src/account.ts` (Rückfrage beim Entfernen eines Kontos), `apps/base/ui/src/i18n/de.ts`, der Abgleich-Selbsttest (`apps/base/ui/src/*selftest*.ts` und `apps/base/src-tauri/src/selftest.rs`, dort wo `OUTDOOR_SELFTEST_SYNC` sitzt), `README.md`, `PLAN.md`
- Test: `apps/base/ui/tests/*.test.mjs` für reine Logik, die dabei entsteht

**Interfaces:**
- Consumes: `Listener::on_sync_pack`, `Unsynced.lists`.
- Produces:
  - Ereignis `sync-pack` (ohne Inhalt) an die Seite, neben dem der Routen.
  - `GearView` und `PackListPage` lesen bei `sync-pack` neu, wenn sie sichtbar sind, auf demselben Weg wie beim Zurückkommen auf die Seite (`setActive(true)`): offene Formulare, getippte Werte und das offene Hinzufügen-Feld bleiben, das Hinzufügen-Feld liest seine Ausrüstung neu. `PackListPage` liest auch bei dem Ereignis der Routen neu (die Sportarten können sich geändert haben; ist die Route weg, greift der vorhandene Weg zurück nach „Planen“).
  - Nach einem Schreibschritt, den der Kern mit `not_found` beantwortet, liest ein offenes Hinzufügen-Feld seine Ausrüstung neu (offener Punkt aus Meilenstein 2).
  - Die Rückfrage beim Entfernen eines Kontos nennt nicht abgeglichene Packlisten mit („{n} Packlisten“), wie Gegenstände und Module.
  - `OUTDOOR_SELFTEST_SYNC` bekommt Schritte: das zweite Gerät (`peer`) legt einen Gegenstand, ein Modul und an einer abgeglichenen Route eine Liste mit einem Haken an; nach der Runde zeigt Base den Gegenstand in „Ausrüstung“ und die Liste mit dem Haken an der Route; Base hakt einen zweiten ab, nach der Runde hat `peer` beide; `peer` löscht den Gegenstand, während in Base das Hinzufügen-Feld der Liste offen ist → er verschwindet dort ohne Meldung und ohne dass die Seite schließt.

- [ ] **Step 1:** Tests für neue reine Logik (falls welche entsteht) zuerst; sonst die Schritte im Selbsttest zuerst schreiben und rot sehen.
- [ ] **Step 2: Umsetzen.**
- [ ] **Step 3: README** (Abschnitt Abgleich: was jetzt mit abgeglichen wird, Konfliktregel in einem Satz; Zeile des Selbsttests) und **PLAN.md** (Stand Packlisten: Meilenstein 3) nachziehen.
- [ ] **Step 4: Gesamtprüfung**, Ergebnisse wie ausgegeben in den Bericht: `cargo fmt --check`; `cargo clippy --workspace --all-targets -- -D warnings`; `cargo test --workspace`; `cargo check -p core-ffi`; `node --test apps/base/ui/tests/*.test.mjs`; `pnpm typecheck`, `pnpm build`; Selbsttests `OUTDOOR_SELFTEST_SYNC` und `OUTDOOR_SELFTEST_ACCOUNTS` gegen einen lokalen Testserver (README beschreibt den Start), `OUTDOOR_SELFTEST_PACK=1`, `OUTDOOR_SELFTEST_GEAR=1`, `OUTDOOR_SELFTEST_SHELL=1`.
- [ ] **Step 5: Commit** „Refresh Base's packing pages after a sync round, self-test and document it“.
