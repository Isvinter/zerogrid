# Abgleich der Flüge (Meilenstein 4): Umsetzungsplan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Sky meldet sich mit einem Konto an und gleicht seine Flüge (IGC-Dateien) mit dem Server ab; Base holt sie von dort ins Flugbuch und legt das Flugbuch am Server ab, sodass ein Flug überall derselbe ist, eine Löschung überall gilt und sich ein neues Handy oder eine neue Base von selbst füllt.

**Architecture:** Am Server gibt es zwei neue Arten von Einträgen. `recording` ist eine IGC-Datei (Kennung aus ihrem Inhalt, wie heute beim Senden an Base); Sky und Base gleichen sie ab. `flight` ist der Eintrag im Flugbuch (Kennung des Flug-Tracks) mit Feldern, seinen Aufzeichnungen und der gewählten Aufzeichnung; nur Base gleicht ihn ab, der Track eines Flugs wird nie übertragen, sondern auf jedem Rechner aus der gewählten IGC-Datei gebildet. Server und Runde aus Meilenstein 2 bleiben unverändert. Sky benutzt `core-storage` nicht: eine neue Crate `sky-sync` hält Konto und Stand in eigenen Dateien und ist das „Lager“ über dem Flug-Ordner.

**Tech Stack:** Rust 1.90, `rusqlite` (bundled), `ureq`, `sha2`, `serde_json`, Tauri + TypeScript (Base), Tauri + JavaScript (Sky).

**Spec:** `docs/superpowers/specs/2026-12-04-konten-touren-abgleich-design.md` – vor jeder Aufgabe lesen, besonders „Sky (Meilenstein 4)“, „Was abgeglichen wird“, „Regeln des Abgleichs“, „Was nicht passieren darf“ und die Listen „Beim Planen von Meilenstein 2/3 ergänzt“. Wie Base Flüge heute übernimmt, steht in `docs/superpowers/specs/2026-12-01-fluege-sky-nach-base-design.md`.

## Global Constraints

- Code, Kommentare und Commit-Messages englisch; Texte der Oberflächen deutsch, im Stil der vorhandenen (Base in `i18n/de.ts`, Sky in `ui/index.html` und `ui/app.js`), Einzahl und Mehrzahl nach dem vorhandenen Muster.
- Workspace-Lints gelten: kein `unwrap()`/`expect()`/`panic!` außerhalb von Tests; eigene Fehlertypen mit `thiserror`. Sky hat eigene, lockerere Regeln (`apps/sky/src-tauri/Cargo.toml`); die neue Crate `sky-sync` folgt den Workspace-Lints.
- Vor jedem Commit: `cargo fmt --all -- --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`. Exit-Status nicht durch Pipes verdecken. Commit-Trailer: `Co-Authored-By: Claude Fable 5.2 <noreply@anthropic.com>`.
- **Der Server (`apps/server`) und die Runde (`core-sync/src/round.rs`, `store.rs`, `sync_client.rs`) werden nicht geändert.** Braucht eine Aufgabe dort doch eine Änderung, anhalten und melden.
- `core-sync`, `core-storage`, `core-app` und `sky-sync` müssen für iOS und Android kompilieren (CI).
- **Übernehmen ist keine Änderung:** Nichts, was der Abgleich schreibt, lässt einen Eintrag als lokal geändert zurück. Nach einer Runde ohne Änderungen überträgt eine zweite Runde keinen Eintrag und keine Datei. Was ein Gerät beim Empfang selbst ausrechnet (erkannter Start, Flugdaten, Punkte des Tracks), ist kein Inhalt eines Eintrags.
- Eine Datei gilt lokal erst als „am Server“, wenn der Server `commit` bestätigt hat. Eine geholte IGC-Datei gilt erst als vorhanden, wenn ihre SHA-256 stimmt, ihre Kennung zu ihrem Inhalt passt (`core_transfer::recording_id`) und sie sich als Flug lesen lässt.
- **Der Flug geht vor:** Sky gleicht nur ab, wenn es gestoppt ist. „Start“ und der Wechsel in den Hintergrund brechen eine Runde sofort ab, ohne auf sie zu warten; im Flug-Ordner liegt nie eine halbe Datei.
- Ohne Konto arbeitet alles wie heute: Aufzeichnen, Flugliste, Löschen, Koppeln und Senden an Base in Sky; Import, Flugbuch und Empfang in Base. Der Status „an Base gesendet“ in Sky bleibt daneben bestehen.
- Passwort und Gerätezugang stehen in keinem Protokoll (auch nicht in Skys `transfer_log`), keiner Fehlermeldung und keinem `Debug`; der Zugang geht nie an eine andere Adresse als die, bei der angemeldet wurde.
- Migration 12 von `core-storage` ergänzt nur; freigegebene Migrationen werden nie geändert.
- Feste Werte: Arten `recording` und `flight`, Rolle `igc`, Format beider Inhalte 1, Abgleich-Stufe 3 (`SYNC_LEVEL`), größte IGC-Datei `core_transfer::MAX_IGC_BYTES`, regelmäßige Runde alle 60 s.
- `Shared::flight_files` wird vor `Shared::inner` genommen, nie danach (siehe `core-app/src/flights/files.rs`); wer Zeilen von Aufzeichnungen oder Originale liest oder ändert, hält es.
- Das Repository ist öffentlich: keine echten Namen, Adressen, Schlüssel oder Flüge in Tests, Doku und Bildern. Beispielnamen: `alex`, `kim`. IGC-Dateien für Tests kommen aus den vorhandenen Testdaten und Erzeugern (`flights/import_tests.rs`, `fixtures/`).
- Tests und Selbsttests arbeiten nur in Wegwerf-Ordnern, nie in den echten Daten (`/mnt/data_ssd/...`, `data/`, `~/zerogrid-server`). Der Server des Nutzers läuft aus `target/release/zerogrid-server`: nicht anhalten, nicht ohne Not `--release` darüber bauen. Skys Smoke-Test schreibt in den App-Ordner: nur mit `HOME` auf einem leeren Wegwerf-Ordner.
- Arbeit auf dem Branch `feature/flight-sync`, PR; an den markierten Stellen anhalten und zeigen; pushen nur nach Rückfrage, **bei der Übergabe für den Mac danach fragen** (der Mac braucht den Branch auf GitHub). Die leere Datei `zerogrid-server` im Wurzelordner gehört dem Nutzer und wird nie eingecheckt.
- Das echte iPhone gleicht nur gegen den echten Server ab. Sky für iOS lässt sich hier nicht bauen: klar benennen, was nur unter Linux (Desktop-Sky) geprüft wurde.

## Review Focus

1. **Derselbe Flug liegt schon in Sky und in Base** (früher direkt gesendet – heute der Normalfall). Erwartet: nach dem ersten Abgleich ein Eintrag, kein zweiter Flug, keine Rückfrage, keine Datei wird geholt, und das Flugbuch in Base ist unverändert. → Tests in Aufgabe 3, 4 und 7.
2. **Flug vor langer Zeit in Base gelöscht, die Datei liegt noch in Sky.** Erwartet: Die alte Löschung löscht nichts am Handy. Der Flug kommt in Base zurück und muss dort noch einmal gelöscht werden; dann ist er überall weg (wie bei Touren, Ergänzung 13 zu Meilenstein 2). → Tests in Aufgabe 2 und 3.
3. **„Start“ während einer Runde, mitten in einer Datei.** Erwartet: Sky startet sofort; die Runde endet von selbst, im Flug-Ordner liegt keine halbe Datei, die nächste Runde setzt fort. → Tests in Aufgabe 6 und 7.
4. **IGC-Datei verschwindet am Handy anders als über „Löschen“ in Sky** (Dateien-App, wiederhergestelltes Backup ohne Stand, Stand ohne Dateien). Erwartet: Das ist keine Löschung; nichts wird am Server oder in Base gelöscht, die Datei kommt wieder. Nur „Löschen“ in Sky löscht überall. → Tests in Aufgabe 6.
5. **Aufzeichnung vom Server überschneidet sich in Base mit einem vorhandenen Flug** (zweites Vario, Flug von Hand eingetragen). Erwartet: dieselbe Rückfrage wie beim Import einer Datei; bis zur Antwort entsteht kein zweiter gezählter Flug, und die Antwort gilt danach auch auf einer zweiten Base. → Tests in Aufgabe 4.
6. **Datei vom Server ist kein lesbarer Flug oder passt nicht zu ihrer Kennung** (beschädigt, falscher Eintrag eines anderen Programms). Erwartet: nichts wird abgelegt, „Konto“ zeigt einen Eintrag mit Problem, keine Schleife aus Holen und Verwerfen. → Tests in Aufgabe 3 und 6.
7. **In Sky wird die einzige Aufzeichnung eines Flugs gelöscht, zu dem in Base Felder, Fotos und Notizen stehen; oder eine von zweien.** Erwartet: Mit der einzigen geht der Flug samt Flugbuch-Eintrag (Entscheidung der Spec); bei zweien bleibt der Flug mit der anderen Aufzeichnung. Ein von Hand eingetragener Flug bleibt ohne Track bestehen. → Tests in Aufgabe 3.
8. **Zwei Bases desselben Kontos bekommen dieselbe neue Aufzeichnung, bevor eine das Flugbuch der anderen kennt.** Erwartet: am Ende ein Flug, nicht zwei. → Tests in Aufgabe 4.

---

## Dateien

| Datei | Aufgabe |
|---|---|
| `crates/core-sync/src/items.rs`, `content.rs` | Arten `recording` und `flight`, ihr Inhalt |
| `crates/core-storage/src/migrations.rs`, `flight_sync.rs` (neu), `flights.rs`, `sync.rs`, `route_sync.rs`, `lib.rs` | Migration 12, Zugriffe für Aufzeichnungen und Flugbuch, Stufe 3 |
| `crates/core-app/src/sync/recording.rs` (neu), `sync/flight.rs` (neu), `sync/store.rs`, `sync/entry.rs`, `sync/files.rs`, `sync/runner.rs`, `sync/mod.rs`, `sync/remove.rs` | Aufzeichnungen und Flugbuch im Lager von Base |
| `crates/core-app/src/flights/import.rs`, `same.rs`, `mod.rs`, `app.rs` | feste Kennung neuer Flüge, Ordnen nach der Runde, Löschen |
| `apps/base/src-tauri/src/sync.rs`, `flights.rs`, `selftest.rs`; `apps/base/ui/src/tours.ts`, `flight-pane.ts`, `account.ts`, `i18n/de.ts`, `sync-selftest.ts` | Zeichen je Flug, Texte, Selbsttest |
| `crates/sky-sync/` (neu): `lib.rs`, `account.rs`, `state.rs`, `store.rs`, `session.rs`, `pace.rs`, `error.rs` | Konto, Stand und Lager von Sky |
| `apps/sky/src-tauri/src/sync.rs` (neu), `lib.rs`, `send.rs`, `smoke.rs`, `Cargo.toml`; `apps/sky/ui/index.html`, `app.js`, `style.css` | Kommandos, Seite „Konto“, Zeichen, Löschen |
| `README.md`, `PLAN.md`, `apps/sky/CLAUDE.md`, Spec, `docs/superpowers/plans/2026-12-06-uebergabe-fluege-mac.md` (neu) | Doku, Übergabe |

---

# Teil A: Kern und Base

### Task 1: `core-sync` – Inhalt von `recording` und `flight`

**Files:**
- Modify: `crates/core-sync/src/items.rs`, `content.rs`
- Test: Unit-Tests in `content.rs`

**Interfaces:**
- Produces:

```rust
// items.rs
pub const KIND_RECORDING: &str = "recording";
pub const KIND_FLIGHT: &str = "flight";
pub const ROLE_IGC: &str = "igc";
// content.rs
pub const RECORDING_FORMAT: u32 = 1;
pub const LOGBOOK_FORMAT: u32 = 1;
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecordingData { pub file_name: String, pub device: Option<String>,
                           /// First and last point of the file.
                           pub first_ms: i64, pub last_ms: i64 }
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HandData { pub date: String, pub start_ms: Option<i64>, pub duration_s: Option<u32> }
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecordingRef { pub id: Uuid,
                          /// Takeoff and landing as the pilot set them; `None`: the detected ones.
                          pub start_ms: Option<i64>, pub end_ms: Option<i64> }
/// The entry of a flight in the log; kind `flight`, id of its track.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LogbookData { pub created_at_ms: i64, pub name: String, pub by_hand: bool, pub confirmed: bool,
                         pub hand: Option<HandData>, pub pilot: Option<String>, pub glider: Option<String>,
                         /// As stored in the column `launch`.
                         pub launch: Option<String>, pub launch_text: Option<String>,
                         pub takeoff_site: Option<String>, pub landing_site: Option<String>,
                         /// The recording that gives the flight its track; one of `recordings`.
                         pub active: Option<Uuid>,
                         /// Sorted by id.
                         pub recordings: Vec<RecordingRef>,
                         /// Recordings the pilot said are not of this flight; sorted.
                         pub apart: Vec<Uuid> }
```

**Festlegungen:**
- Kein Feld für erkannten Start, Hinweis, Flugdaten, Statistik oder Punkte: das rechnet jeder Rechner aus der Datei.
- Fehlende optionale Felder lesen sich als `None` bzw. leere Liste (`#[serde(default)]`), unbekannte Felder werden überlesen, wie bei den anderen Inhalten.

- [ ] **Step 1: Tests schreiben** – `recording_data_round_trips`; `logbook_data_round_trips` (von Hand mit `hand`, ohne Aufzeichnung; und mit zwei Aufzeichnungen, eine mit gesetzten Zeiten, `apart` mit einer Kennung); `logbook_defaults` (`{"created_at_ms":1,"name":"","by_hand":true,"confirmed":true}` liest sich mit leeren Listen und `None`); `unknown_fields_are_ignored` um beide ergänzen.
- [ ] **Step 2:** `cargo test -p core-sync` – schlägt fehl. **Step 3:** Schreiben. **Step 4:** Tests grün, fmt, clippy.
- [ ] **Step 5:** Commit `Add the recording and logbook items to core-sync`.

### Task 2: `core-storage` – Migration 12 und Zugriffe

**Files:**
- Create: `crates/core-storage/src/flight_sync.rs`
- Modify: `crates/core-storage/src/migrations.rs`, `flights.rs`, `sync.rs`, `route_sync.rs`, `lib.rs`
- Test: `crates/core-storage/tests/sync_flights.rs` (neu); Test der Migration in `migrations.rs`; Ergänzungen in `tests/scope.rs`

**Interfaces:**
- Produces:

```rust
// sync.rs
pub enum SyncKind { Track, Media, Route, Recording, Flight }
// flight_sync.rs
/// A flight as the synchronisation sees it, deleted ones included.
pub struct SyncFlight { pub id: Uuid, pub name: String, pub created_at_ms: i64, pub updated_at_ms: i64,
                        pub deleted: bool, pub row: FlightRow,
                        /// Its live recordings, sorted by id.
                        pub recordings: Vec<RecordingRow>,
                        /// Sorted.
                        pub apart: Vec<Uuid>,
                        /// The server's state that waits for recordings to arrive, as stored.
                        pub pending: Option<String> }
impl Storage {
    /// A recording of the scope, deleted ones included.
    pub fn sync_recording(&self, id: Uuid) -> Result<RecordingRow, StorageError>;
    /// Marks a live recording whose `rev` is still `seen` as deleted at `updated_at_ms`; synchronised.
    /// It leaves its flight; the flight itself is not touched.
    pub fn put_server_recording_deleted(&mut self, id: Uuid, updated_at_ms: i64, seen: i64)
        -> Result<PutSynced, StorageError>;
    pub fn sync_flight(&self, id: Uuid) -> Result<SyncFlight, StorageError>;
    /// Creates the flight with this id (an empty track of the activity flight, its row) if it is
    /// absent, and writes name, creation time, row fields, deletion and `pending` if the track's
    /// `rev` is still `seen` (`None`: absent). Never recordings, `active` or points. Not yet
    /// synchronised: the caller places recordings in the same transaction and ends with `set_synced`.
    pub fn put_server_flight(&mut self, flight: &SyncFlight, seen: Option<i64>)
        -> Result<PutSynced, StorageError>;
    pub fn set_flight_pending(&mut self, id: Uuid, pending: Option<&str>) -> Result<(), StorageError>;
    /// Flights of the scope with a waiting server state.
    pub fn flights_pending(&self) -> Result<Vec<Uuid>, StorageError>;
}
```

- `sync_changed`, `sync_mark`, `set_synced`, `touch_synced`, `set_sync_problem`, `restamp_future`, `sync_states`, `sync_backlog`, `unsynced` und `purge_owner` kennen die beiden neuen Arten. `sync_changed` liefert Eltern vor Kindern in der Reihenfolge `Recording`, `Flight`, `Track`, `Media`.

**Festlegungen:**
- **Migration 12:**

```sql
-- `rev` rises when a recording is deleted or made anew; `server_rev` is the `rev` the server has.
ALTER TABLE flight_recordings ADD COLUMN rev INTEGER NOT NULL DEFAULT 1;
ALTER TABLE flight_recordings ADD COLUMN server_rev INTEGER NOT NULL DEFAULT 0;
-- Time of the deletion or of making it anew; 0: the end of the recording (`last_ms`) counts.
ALTER TABLE flight_recordings ADD COLUMN updated_at INTEGER NOT NULL DEFAULT 0;
-- The server's state of a flight whose recordings are not all here yet (JSON of the item's data).
ALTER TABLE flights ADD COLUMN pending_json TEXT;
```

- **Zeichen einer Aufzeichnung:** `rev`/`server_rev` der Zeile; Zeit ist `updated_at`, bei 0 `last_ms`. So ergibt dieselbe Datei auf jedem Gerät dieselbe Zeit. `rev` steigt nur, wenn `deleted` wechselt (Löschen des Flugs, „neu anlegen“); dann wird `updated_at` gesetzt (später als der Stand davor, mindestens 1 ms). Zugehörigkeit zu einem Flug, Rückfrage und gesetzte Zeiten ändern `rev` der Aufzeichnung nicht.
- **Zeichen eines Flugs** ist das seines Tracks: `tracks.rev`, `tracks.synced_rev`, `tracks.updated_at`, `tracks.deleted_at` der Tracks mit Aktivität Flug. Für Art `Track` bleiben Flüge ausgeschlossen wie heute. Der Test der Migration prüft, dass jeder vorhandene Flug einer Datenbank im Stand 11 danach als geändert gilt (`rev > synced_rev`); ist das für vorhandene Zeilen nicht so, setzt Migration 12 `synced_rev = 0` für Tracks der Aktivität Flug.
- **Was einen Flug lokal ändert** (Track bekommt `rev + 1` und eine spätere `updated_at`): `put_flight`, wenn sich `by_hand`, `confirmed`, `hand`, ein Feld oder `active` gegenüber der gespeicherten Zeile ändert; `update_recording`, wenn sich `flight` oder die gesetzten Zeiten ändern (alter und neuer Flug); `set_apart`/`clear_apart` (der genannte Flug); Umbenennen und Löschen wie bei jedem Track. `data_json` allein ändert nichts.
- `put_server_flight` mit `deleted` tut an Track, Medien und Zeilen dasselbe wie das Löschen eines Flugs in `App::delete_track`, mit der Zeit des Servers. Die Aufzeichnungen des Flugs markiert es nicht als gelöscht; deren eigene Einträge tun das.
- **Stufe 3** (`raise_sync_level(user, 3)`, in derselben Transaktion wie bisher Zeiger auf 0): zusätzlich gelten gelöschte Flüge (`synced_rev = 0`) und gelöschte Aufzeichnungen (`server_rev = 0`), die nie am Server waren, als abgeglichen und werden nicht gesendet.
- `sync_states` liefert für einen Flug: Fehler, wenn er oder eine seiner Aufzeichnungen ein Problem oder eine fehlgeschlagene Datei hat; „Dateien unvollständig“, solange `pending_json` gesetzt ist oder Medien fehlen; „wartet“, solange er oder eine seiner Aufzeichnungen geändert ist; sonst abgeglichen. `unsynced().flights` zählt lebende Flüge, die selbst oder mit einer Aufzeichnung nicht am Server sind (bisher: alle).
- Medien eines Flugs werden wie Medien einer Tour geliefert und gezählt (bisher ausgelassen); ihr Elternteil ist der Flug.

- [ ] **Step 1: Tests schreiben** (`tests/sync_flights.rs`, Muster `tests/sync_routes.rs`)
  - `migration_12_only_adds` (Schnappschuss wie bei Migration 8/11) und `existing_flights_count_as_changed`.
  - `recording_time_is_its_end_until_deleted`: neu → Zeit `last_ms`, `rev` 1, geändert; nach `set_synced` nicht geändert; als gelöscht markiert → `rev` 2, Zeit > `last_ms`.
  - `recording_rev_ignores_membership`: Zugehörigkeit und gesetzte Zeiten ändern `rev` der Aufzeichnung nicht, aber `rev` des Flugs (beim Wechsel: beider Flüge).
  - `flight_changes_only_on_logbook_content`: `put_flight` mit gleichem Inhalt und neuem `data_json` → kein neues `rev`; je ein geändertes Feld, `confirmed`, `active`, `set_apart` → neues `rev`.
  - `changed_lists_parents_first`: Aufzeichnung, Flug, Tour und ein Foto am Flug kommen in dieser Reihenfolge; ein Flug erscheint nie als `Track`.
  - `put_server_flight_creates_and_is_not_a_change` (nach `set_synced` ist `sync_changed` leer); `put_server_flight_refuses_a_changed_one` (`seen` veraltet → `PutSynced::Changed`, nichts geschrieben); `put_server_flight_deleted_keeps_recordings`.
  - `level_3_forgets_unsent_deletions` (gelöschter Flug und gelöschte Aufzeichnung, nie am Server → danach nicht in `sync_changed`; eine gelöschte, die am Server war und wieder geändert wurde, bleibt).
  - `restamp_future` für beide Arten; `unsynced_counts_only_unsent_flights`; `purge_owner` nimmt die neuen Spalten mit; `tests/scope.rs`: Zugriffe des einen Besitzers sehen nichts des anderen.
- [ ] **Step 2:** `cargo test -p core-storage` – schlägt fehl. **Step 3:** Schreiben. **Step 4:** Alle Tests des Workspace grün (vorhandene Tests, die Schema 11 oder „alle Flüge zählen“ festhalten, anpassen), fmt, clippy.
- [ ] **Step 5:** Commit `Add migration 12 and the storage access for synchronised flights`.

### Task 3: `core-app` – Aufzeichnungen im Lager

**Files:**
- Create: `crates/core-app/src/sync/recording.rs`
- Modify: `crates/core-app/src/sync/store.rs`, `entry.rs`, `files.rs`, `mod.rs`, `runner.rs`; `crates/core-app/src/flights/import.rs`, `same.rs`, `mod.rs`; `crates/core-app/src/app.rs`
- Test: `crates/core-app/tests/sync_recordings.rs` (neu, zwei Clients gegen einen echten Server wie die vorhandenen Abgleich-Tests)

**Interfaces:**
- Consumes: Aufgabe 1 und 2.
- Produces:

```rust
// sync/store.rs
impl AppStore {
    /// Base: recordings and the flight log are synchronised too. Trail leaves both kinds out.
    pub(crate) fn with_flights(self) -> AppStore;
    /// Recordings whose files arrived in this round and wait to be settled.
    pub(crate) fn take_arrived_recordings(&mut self) -> Vec<Uuid>;
}
// sync/recording.rs
pub(super) fn draft_recording(storage: &mut Storage, data_dir: &Path, id: Uuid, mark: SyncMark) -> Result<Draft, StorageError>;
pub(super) fn take_recording(storage: &mut Storage, cx: &Context<'_>, remote: &Item, mark: Option<SyncMark>) -> Result<Taken, StorageError>;
/// The checked file at `part` becomes a recording of the account, or the one it has again.
pub(super) fn recording_arrived(shared: &Shared, owner: Scope, row: &SyncFile, part: &Path) -> Result<bool, AppError>;
// flights/mod.rs
/// The id of the flight a recording gets when it becomes a flight of its own.
pub fn flight_id_of(recording: Uuid) -> Uuid;
```

**Festlegungen:**
- **Nur Base** gleicht die beiden Arten ab (`with_flights`, gesetzt wo `fetch_all` für Base gesetzt wird). In Trail bleiben sie unbekannte Arten (`Took::Skipped`), wie heute.
- **Eintrag einer Aufzeichnung** (`draft_recording`): `RecordingData` aus der Zeile, Zeit aus dem Zeichen, eine Datei `igc` (SHA-256 der Zeile, Größe des Originals in `flights/<id>.igc`). Gelöscht: ohne Inhalt und Dateien. Abgeglichen werden alle Aufzeichnungen des Kontos, auch wartende. Fehlt das Original einer lebenden Aufzeichnung und nennt der Stand des Servers die Datei nicht: Problem `missing_file`, sie wird ausgelassen.
- **Übernehmen** (`take_recording`), geprüft wird vorher: genau eine Datei `igc`, Größe ≤ `MAX_IGC_BYTES`, `recording_id(sha256) == id`; sonst `not_taken`.
  - Lebend, hier unbekannt: Zeile in `sync_files` (`igc`, nicht gehalten, gewünscht); die Zeile der Aufzeichnung entsteht erst mit der Datei.
  - Lebend, hier lebend: abgeglichen; liegt das Original hier, gilt die Datei als gehalten und wird nicht geholt.
  - Lebend, hier gelöscht und nicht lokal geändert: Datei gewünscht; mit ihr wird die Aufzeichnung neu angelegt wie beim Import mit `FlightMode::Recreate`.
  - Gelöscht, hier unbekannt: `Skipped`. Gelöscht, hier lebend: `put_server_recording_deleted`, das Original wird entfernt, wenn es keiner mehr braucht (`files::remove_unused`), und der Flug folgt: Hat er eine andere lebende Aufzeichnung, bleibt er (war die gelöschte gewählt, wird die älteste übrige gewählt, wie in `detach_recording`); ist er von Hand eingetragen, bleibt er ohne Track; sonst wird er gelöscht wie mit `App::delete_track`. Was dabei am Flug geschieht, ist eine lokale Änderung des Flugs und geht hoch.
- **Datei angekommen** (`recording_arrived`, aus `Store::downloaded` für Rolle `igc`): ohne Sperre lesen und Start erkennen wie `import_flight_in`; unlesbar, zu groß oder Kennung passt nicht → die Datei gilt als fehlgeschlagen (wie ein unlesbarer Plan), nichts wird abgelegt. Sonst Original ablegen und die Zeile für den Besitzer des Kontos anlegen, sofort abgeglichen (`server_rev = rev`). Gehört die Kennung einem anderen Konto auf diesem Rechner (`StorageError::OtherOwner`): Problem am Eintrag, nichts wird geändert.
- **Ordnen nach der Runde:** Die neue Aufzeichnung wartet zunächst (bzw. bekommt ihren unbestätigten Flug, wenn kein Start erkannt wurde, wie beim Import). Nach jeder Runde, in der Aufzeichnungen ankamen, ordnet der Läufer mit `flights::settled` (unter `flight_files`, im Besitz des Kontos): eigener Flug oder Rückfrage, genau wie nach einem Import. Was dabei entsteht, ist eine lokale Änderung; eine Runde folgt bald (`changed_locally`), und die App erfährt es über das vorhandene Ereignis für geänderte Touren.
- **Feste Kennung neuer Flüge:** `create_flight` gibt dem Flug die Kennung `flight_id_of(recording)` (UUID aus den ersten 16 Bytes von SHA-256 über `b"zerogrid flight\0"` und den 16 Bytes der Kennung der Aufzeichnung, gebaut wie `recording_id`), wenn es auf diesem Rechner noch keinen Track mit dieser Kennung gibt (gelöschte und die anderer Konten eingeschlossen); sonst wie bisher eine zufällige. Das gilt für jeden Weg (Datei, direkte Sendung, Abgleich).
- **Dateien:** `uploads`/`open_file` liefern das Original; IGC-Dateien sind nie `large` und gehen immer. `downloads` holt sie in Base immer.
- **Löschen in Base:** `App::delete_track` bleibt, wie es ist; über Aufgabe 2 gelten Flug und Aufzeichnungen danach als geändert und gehen als Löschung hoch.

- [ ] **Step 1: Tests schreiben** (`tests/sync_recordings.rs`; die Gegenstelle ist ein zweiter `App` als Base oder ein nackter `SyncClient`, der Einträge und Dateien wie Sky schickt)
  - `recording_from_server_becomes_a_flight`: Client schickt Eintrag und IGC → nach zwei Runden hat Base einen bestätigten Flug mit Track, Kennung `flight_id_of`; eine dritte Runde überträgt nichts.
  - `same_file_on_both_sides_is_one_entry` (Review Focus 1): Base hat die Datei importiert, der Client schickt denselben Eintrag → kein zweiter Flug, keine Rückfrage, kein Download, Flugbuch unverändert (Vergleich von `tours_overview` vorher und nachher).
  - `overlapping_recording_asks` (Review Focus 5): vorhandener Flug, überschneidende Aufzeichnung vom Server → `tours_overview().questions` hat eine Frage, kein neuer bestätigter Flug.
  - `deletion_from_server_takes_the_flight` und `…_keeps_a_flight_with_another_recording` und `…_keeps_a_hand_flight` (Review Focus 7).
  - `deleting_in_base_deletes_at_the_server`: `delete_track` → Eintrag der Aufzeichnung am Server gelöscht.
  - `old_deletion_does_not_delete_elsewhere` (Review Focus 2): Flug in Base gelöscht, bevor das Konto Stufe 3 hatte; Client schickt die lebende Aufzeichnung → sie bleibt am Server lebend, in Base entsteht der Flug neu.
  - `bad_file_is_a_problem_not_a_loop` (Review Focus 6): Datei mit passender SHA, die kein IGC ist; und ein Eintrag, dessen Kennung nicht zur Datei passt → nichts abgelegt, `sync_status` nennt ein Problem, weitere Runden laden nichts erneut.
  - `missing_original_is_a_problem`; `trail_ignores_flights` (ein Lager ohne `with_flights` überliest beide Arten und ein Foto, dessen Elternteil ein Flug ist, ohne Fehler).
  - `interrupted_download_resumes` für eine IGC-Datei (Muster der vorhandenen Tests).
- [ ] **Step 2:** `cargo test -p core-app --test sync_recordings` – schlägt fehl. **Step 3:** Schreiben. **Step 4:** Workspace grün, fmt, clippy.
- [ ] **Step 5:** Commit `Synchronise flight recordings in Base`.

### Task 4: `core-app` – Flugbuch im Lager

**Files:**
- Create: `crates/core-app/src/sync/flight.rs`
- Modify: `crates/core-app/src/sync/store.rs`, `entry.rs`, `recording.rs`, `mod.rs`, `remove.rs`, `status.rs`
- Test: `crates/core-app/tests/sync_logbook.rs` (neu, zwei Bases gegen einen echten Server)

**Interfaces:**
- Consumes: Aufgabe 1 bis 3.
- Produces:

```rust
// sync/mod.rs
pub(crate) const SYNC_LEVEL: u32 = 3;      // 1 tours, 2 also routes, 3 also flights
// sync/flight.rs
pub(super) fn draft_flight(storage: &mut Storage, id: Uuid, mark: SyncMark) -> Result<Draft, StorageError>;
pub(super) fn take_flight(storage: &mut Storage, cx: &Context<'_>, remote: &Item, mark: Option<SyncMark>) -> Result<Taken, StorageError>;
/// Places the recordings a flight's waiting server state names as far as they are here, and gives
/// the flight its track once the chosen one is. Clears the waiting state when all are placed.
pub(super) fn place_pending(storage: &mut Storage, data_dir: &Path, flight: Uuid) -> Result<(), AppError>;
```

**Festlegungen:**
- **Eintrag eines Flugs** (`draft_flight`): `LogbookData` aus `sync_flight`; gelöscht ohne Inhalt. Wartet am Flug noch ein Stand des Servers (`pending`), nennt der Entwurf `recordings`, `active` und `apart` aus diesem Stand und nur Name und Felder von hier, damit eine Änderung eines Felds keine Aufzeichnung wegnimmt. Unbestätigte Flüge gehen mit.
- **Übernehmen** (`take_flight`), eine Transaktion:
  1. Gelöscht: hier unbekannt → `Skipped`; sonst `put_server_flight` mit `deleted`.
  2. Lebend: `put_server_flight` (legt den Flug mit leerem Track an, wenn er fehlt), `apart` des Flugs durch die genannten ersetzen, den Stand als `pending` ablegen und `place_pending` rufen, zum Schluss `set_synced` auf das dann erreichte `rev`.
  3. Inhalt nicht lesbar oder neueres Format: `not_taken`.
- **`place_pending`:** Jede genannte Aufzeichnung, deren Zeile hier lebt, gehört danach zu diesem Flug (auch wenn sie in einem anderen war oder wartete), mit den genannten gesetzten Zeiten, ohne Rückfrage. Aufzeichnungen, die zu diesem Flug gehörten und nicht mehr genannt sind, warten wieder (das Ordnen nach der Runde entscheidet). Ist die genannte gewählte Aufzeichnung hier und ihr Original lesbar, bekommt der Flug mit `apply_recording` seinen Track; ohne gewählte (von Hand) bleibt er ohne. Sind alle genannten hier, wird `pending` geleert. Fehlt noch eine, bleibt `pending`, und der Flug steht schon in der Liste, bis dahin ohne oder mit seinem bisherigen Track. Ein Flug, den das leer zurücklässt (ein anderer Flug hat ihm die letzte Aufzeichnung genommen, nicht von Hand), bleibt bestehen, bis sein eigener Eintrag vom Server etwas anderes sagt.
- `recording_arrived` (Aufgabe 3) ruft nach dem Anlegen der Zeile `place_pending` für jeden Flug aus `flights_pending`, der die Aufzeichnung nennt; so wartet sie nicht und es gibt keine Rückfrage. Nur Aufzeichnungen, die kein Flug nennt, werden nach der Runde geordnet.
- **Fotos und Notizen eines Flugs** gehen in Base wie die einer Tour, mit dem Flug als Elternteil (`entry::may_take_track` lässt Flüge zu, wenn das Lager Flüge abgleicht; die Sperre für Flüge als Art `track` bleibt). Der Server prüft nur, dass es den Elternteil gibt.
- **Stufe 3:** Beim ersten Start holt jedes Gerät einmal alles neu (wie bei Stufe 2); das lädt keine Datei neu.
- `remove.rs`/`status.rs`: „Konto von diesem Rechner entfernen“ zählt Flüge nach `unsynced()`; ein Problem an einer Aufzeichnung oder einem Flug erscheint in `sync_status` wie die anderen.
- Das Startguthaben des Flugbuchs (`flight_start_value`) ist eine Einstellung und wird nicht abgeglichen.

- [ ] **Step 1: Tests schreiben** (`tests/sync_logbook.rs`; Base A und Base B mit demselben Konto)
  - `empty_base_fills` : A hat einen Flug aus einer Datei mit geänderten Feldern und Namen, einen Flug mit zwei Aufzeichnungen (die zweite gewählt, Zeiten von Hand gesetzt), einen von Hand, eine Antwort „nicht derselbe Flug“ und ein Foto mit Notiz an einem Flug. Nach den Runden zeigt B dasselbe: `tours_overview` und `flight_detail` gleichen sich bis auf Werte, die jeder Rechner rechnet; keine Rückfrage in B; eine weitere Runde auf beiden überträgt nichts.
  - `field_change_travels_both_ways`; `later_change_wins` (beide ändern dasselbe Feld, die spätere Zeit steht am Ende auf beiden).
  - `choice_and_times_travel` (`choose_recording`, `set_recording_times`, `detach_recording` in A → B gleich; der abgetrennte Flug hat auf beiden dieselbe Kennung).
  - `deleted_flight_is_deleted_on_the_other`; `hand_flight_travels_and_is_deleted`.
  - `field_change_while_recordings_are_missing` : B hat den Eintrag, aber die IGC noch nicht (Download im Test gesperrt), ändert ein Feld → am Server bleibt die Liste der Aufzeichnungen vollständig.
  - `two_bases_one_new_recording` (Review Focus 8): beide holen dieselbe neue Aufzeichnung, bevor eine den Flug der anderen kennt → am Ende auf beiden genau ein Flug mit derselben Kennung.
  - `answer_travels` (Review Focus 5): Frage in A beantwortet (einmal „derselbe“, einmal „nicht derselbe“) → B fragt nicht und hat dasselbe Ergebnis.
  - `level_3_pulls_once`: ein Konto mit Stufe 2 und Zeiger hinter den Flug-Einträgen bekommt sie nach dem Start; nichts wird doppelt hochgeladen.
- [ ] **Step 2:** `cargo test -p core-app --test sync_logbook` – schlägt fehl. **Step 3:** Schreiben. **Step 4:** Workspace grün, fmt, clippy.
- [ ] **Step 5:** Commit `Synchronise the flight log between Bases`.

### Task 5: Base – Zeichen, Texte, Selbsttest

**Files:**
- Modify: `apps/base/src-tauri/src/sync.rs`, `flights.rs`, `selftest.rs`; `apps/base/ui/src/tours.ts`, `flight-pane.ts`, `account.ts`, `i18n/de.ts`, `sync-selftest.ts`

**Interfaces:**
- Consumes: `App::sync_states` (enthält jetzt Flüge), `FlightDetail` (neu: `pub pending: bool` – der Stand des Servers wartet noch auf Aufzeichnungen), das vorhandene Ereignis für geänderte Touren.

**Festlegungen:**
- Jeder Flug zeigt in der Liste dasselbe Zeichen wie eine Tour. Ohne Konto gibt es keines.
- Kommt ein Flug oder eine Rückfrage durch den Abgleich, erscheint er ohne Neuladen und ohne Meldung mit Knopf, wie Touren. Ist der Flug offen, zeigt die Ansicht den neuen Stand; ein Feld, in dem gerade geschrieben wird, ändert der Abgleich nicht (wie bei Notizen).
- Texte (`i18n/de.ts`):
  - Rückfrage beim Löschen eines Flugs mit Konto: vorhandener Text und dahinter „Er wird auch am Server und in Sky gelöscht.“
  - Flug mit `pending`: „Die Aufzeichnung wird noch geholt …“ an der Stelle des Tracks.
  - „Konto“: Die Zeile zum Stand nennt Flüge nach dem Muster der Touren und Routen (`.one`/`.many`); die Warnung beim Entfernen des Kontos zählt Flüge jetzt richtig.
- Die erste Anmeldung fragt wie bisher „… Touren, … Routen und … Flüge … gehören künftig zum Konto“; daran ändert sich nichts.

- [ ] **Step 1:** Selbsttest `OUTDOOR_SELFTEST_SYNC` (echte Maus- und Tastatureingaben, Server im Wegwerf-Ordner) um diese Schritte ergänzen: ein zweiter Client schickt eine Aufzeichnung → der Flug erscheint in der Liste mit Zeichen „abgeglichen“; Feld „Startplatz“ in Base ändern → der Eintrag `flight` am Server trägt es; Flug in Base löschen (Rückfrage nennt Server und Sky) → Aufzeichnung und Flug am Server gelöscht; der zweite Client löscht eine Aufzeichnung → der Flug verschwindet aus der Liste.
- [ ] **Step 2:** Schreiben; `npm`-Prüfungen der Oberfläche (Typen, Lint) und alle vorhandenen Selbsttests von Base, die Flüge berühren (`flight-selftest`, `flightmap-selftest`, Sync), laufen grün.
- [ ] **Step 3:** Commit `Show synchronised flights in Base`.
- [ ] **Step 4: Anhalten und dem Nutzer zeigen** (Base aus dem Branch gegen einen Server im Wegwerf-Ordner; nicht gegen die echten Daten). Erst nach seiner Freigabe weiter mit Teil B.

---

# Teil B: Sky

### Task 6: `sky-sync` – Konto, Stand und Lager über dem Flug-Ordner

**Files:**
- Create: `crates/sky-sync/Cargo.toml`, `src/lib.rs`, `error.rs`, `account.rs`, `state.rs`, `store.rs`, `session.rs`, `pace.rs`; Eintrag im Workspace (`Cargo.toml`)
- Test: Unit-Tests je Modul; `crates/sky-sync/tests/rounds.rs` (gegen einen echten Server); `crates/core-app/tests/sync_sky_base.rs` (Sky und Base an einem Server; `sky-sync` als `dev-dependency` von `core-app`)

**Interfaces:**
- Consumes: `core_sync` (`AccountClient`, `SyncClient`, `run_round`, `Store`, `link::parse_code_link`), `core_transfer::{recording_id, MAX_IGC_BYTES}`, `vario_engine::flights`, `flight_core::flight_recording::FlightRecording`.
- Produces:

```rust
/// Everything of the synchronisation of Sky; `dir` is a folder of its own next to `transfer`.
pub struct SkySync { /* … */ }
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AccountInfo { pub login: String, pub display: String, pub server: String }
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FlightSync { Synced, Waiting, /* unreadable or no takeoff */ NotSynced, Problem }
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SyncInfo { pub account: Option<AccountInfo>, pub running: bool, pub last_sync_at_ms: Option<i64>,
                      /// `unreachable`, `signed_out` (the server no longer knows this device), `clock`, `storage`.
                      pub problem: Option<String>, pub waiting: u32, pub problems: u32 }
pub enum SignIn { Password { login: String, password: String },
                  Invite { code: String, password: String },
                  DeviceCode { code: String } }
impl SkySync {
    pub fn open(dir: &Path, flights_dir: &Path) -> SkySync;
    pub fn info(&self) -> SyncInfo;
    /// Flights in the folder that would go to the account (readable, takeoff detected).
    pub fn flights_to_claim(&self) -> Result<u32, SkySyncError>;
    pub fn sign_in(&self, server: &str, device_name: &str, how: SignIn) -> Result<AccountInfo, SkySyncError>;
    /// Forgets account and state; the flights stay. Tells the server, if it can be reached.
    pub fn sign_out(&self);
    /// The address of the server changed: like `sign_out`, without a word to the old address.
    pub fn server_changed(&self, server: &str);
    /// One round. `forced`: "Jetzt abgleichen" or a local change; otherwise nothing happens before
    /// the next round is due. Ends at once when `cancel` is set.
    pub fn round(&self, forced: bool, cancel: &AtomicBool) -> Result<SyncInfo, SkySyncError>;
    pub fn flight_states(&self) -> Result<HashMap<String, FlightSync>, SkySyncError>;   // by file name
    /// Deletes a flight of the folder; with an account the deletion goes everywhere.
    pub fn delete_flight(&self, file_name: &str) -> Result<(), SkySyncError>;
}
// pace.rs
/// When the next unforced round may begin: 60 s after a good one; after a failed one 60 s,
/// doubling with each failure in a row up to 10 min.
pub fn next_round_at(last_end: Instant, failures_in_a_row: u32) -> Instant;
```

**Festlegungen:**
- **Dateien** im Ordner `sync` des App-Ordners (nicht im Dokumente-Ordner, nicht im Backup; wie `transfer`): `account.json` (Nutzer, Anmeldename, Anzeigename, Serveradresse, Gerät, Zugang, Zeiger, letzter Abgleich) und `state.json` (je Aufzeichnung: Dateiname oder keiner, SHA-256, Größe, Änderungszeit der Datei, `rev`, `server_rev`, Zeit, gelöscht, „Server hat die Datei“, „gewünscht“, „fehlgeschlagen“, Problem), dazu `parts/<sha256>` für laufende Downloads. Jede Änderung schreibt die ganze Datei daneben und benennt um (wie `flight_out/store.rs`). Eine unlesbare `state.json` zählt als leer; eine unlesbare `account.json` als abgemeldet. `Debug` zeigt den Zugang nie.
- **Vor jeder Runde** liest Sky den Flug-Ordner (`vario_engine::flights::list`): Eine Datei, die lesbar ist, einen erkannten Start hat, höchstens `MAX_IGC_BYTES` groß ist und sich mit `FlightRecording::read` lesen lässt, bekommt einen Eintrag (Kennung `recording_id`, Zeit `last_ms`, `rev` 1). Ob eine bekannte Datei unverändert ist, sagen Name, Größe und Änderungszeit; nur sonst wird sie neu gehasht. Versteckte Sitzungsdateien und alle anderen Dateien bleiben unberührt.
- **Fehlt die Datei eines lebenden Eintrags, ist das keine Löschung** (Review Focus 4): Der Eintrag gilt als „gewünscht“, und die Datei wird wieder geholt, sobald der Server sie hat. Nur `delete_flight` markiert als gelöscht (`rev + 1`, Zeit jetzt und später als davor) und entfernt die Datei.
- **Übernehmen:** Nur Art `recording`, Format 1, genau eine Datei `igc`, `recording_id(sha256) == id`, Größe ≤ `MAX_IGC_BYTES`; alles andere `Skipped`. Lebend und hier unbekannt oder hier gelöscht und nicht lokal geändert → gewünscht. Gelöscht und hier lebend, nicht lokal geändert → Datei entfernen, Eintrag gelöscht. Sonst entscheidet die Runde wie überall (spätere Änderung gewinnt).
- **Geholte Datei:** nach der Prüfung der SHA-256 muss sie sich als Flug lesen lassen, sonst gilt sie als fehlgeschlagen. Sie kommt unter dem Dateinamen des Eintrags in den Flug-Ordner, wenn der ein Name ist, den die Flugliste zeigt; sonst unter dem Namen, den Sky einer Aufzeichnung mit diesem Beginn gibt (`flightlog::file_name`). Liegt dort schon eine andere Datei, bekommt der Name vor der Endung `-2`, `-3` … Geschrieben wird neben das Ziel und umbenannt.
- **Anmelden:** `sign_in` legt das Gerät mit App `sky` an und schreibt `account.json`; `state.json` beginnt leer. Ein QR-Code oder eine Zeile `zerogrid://login?…` bzw. `zerogrid://invite?…` wird mit `parse_code_link` gelesen; nennt er eine Serveradresse, gilt für sie dieselbe Regel wie in Trail (`core-app/src/accounts.rs`). Antwortet der Server später „Zugang ungültig“, ist Sky abgemeldet (`problem: signed_out`), die Dateien bleiben.
- **Abmelden** vergisst Konto und Stand; alle Flüge bleiben als Dateien. Danach kann sich jedes Konto anmelden; die Rückfrage der App nennt, dass die Flüge dann zu diesem Konto gehören.
- **Runde:** `Policy { large_files: false }`; IGC-Dateien sind nie `large`. Eine Zeit mehr als 24 h voraus wird wie in `core-app` vor der Runde auf jetzt gestellt; lehnt der Server eine Zeit ab, ist das `problem: clock`.

- [ ] **Step 1: Tests schreiben**
  - `state.rs`/`account.rs`: schreiben und lesen, unlesbare Datei, `Debug` ohne Zugang.
  - `pace.rs`: `next_round_at` für 0, 1, 2, 5 und 20 Fehler (60 s, 60 s, 120 s, 600 s, 600 s).
  - `tests/rounds.rs`: `new_flight_goes_up`; `empty_phone_fills` (zweites Sky desselben Kontos bekommt die Dateien, byte-gleich, unter demselben Namen); `name_collision_gets_a_suffix`; `delete_goes_everywhere` (zweites Sky verliert die Datei); `vanished_file_comes_back` und `restored_folder_without_state` (Review Focus 4: nichts wird gelöscht, nichts doppelt); `no_takeoff_and_unreadable_stay_home`; `bad_file_from_server_is_a_problem` (Review Focus 6); `cancel_leaves_no_half_file` (Review Focus 3: `cancel` mitten im Download → im Flug-Ordner nichts Neues, nächste Runde setzt fort); `second_round_transfers_nothing`; `signed_out_by_server`; `sign_out_keeps_flights`; `server_changed_forgets_the_token` (keine Anfrage mit dem alten Zugang an die neue Adresse); `unforced_round_waits_until_due`.
  - `core-app/tests/sync_sky_base.rs`: `sky_flight_reaches_the_logbook`; `sent_before_is_one_flight` (Review Focus 1: dieselbe Datei wurde vorher direkt in Base importiert); `deleting_in_sky_deletes_the_flight_in_base`; `deleting_in_base_removes_the_file_in_sky`; `file_imported_in_base_reaches_sky`; `old_base_deletion_brings_the_flight_back` (Review Focus 2).
- [ ] **Step 2:** `cargo test -p sky-sync` – schlägt fehl. **Step 3:** Schreiben. **Step 4:** Workspace grün, fmt, clippy; `cargo check -p sky-sync --target aarch64-apple-ios` bzw. die Ziele der CI.
- [ ] **Step 5:** Commit `Add sky-sync: account and synchronisation of Sky's flights`.

### Task 7: Sky – Kommandos, Seite „Konto“, Zeichen, Löschen

**Files:**
- Create: `apps/sky/src-tauri/src/sync.rs`
- Modify: `apps/sky/src-tauri/src/lib.rs`, `send.rs`, `smoke.rs`, `Cargo.toml`, `capabilities/`; `apps/sky/ui/index.html`, `app.js`, `style.css`

**Interfaces:**
- Consumes: Aufgabe 6.
- Produces (Tauri-Kommandos): `account_info() -> SyncInfo`, `account_available() -> bool` (der Server unter „ZeroGrid Server“ hat Konten eingerichtet), `account_claim_count() -> u32`, `account_sign_in(login, password)`, `account_redeem_invite(code, password)`, `account_scan_code() -> QrScan`, `account_use_code(code, password?)`, `account_sign_out()`, `account_sync(forced: bool) -> SyncInfo`, `flight_sync_states() -> { [fileName]: FlightSync }`; Ereignis `account-sync` mit `SyncInfo` am Ende jeder Runde.

**Festlegungen:**
- **Sperre:** Eine Runde läuft über dieselbe Art Sperre wie das Senden (`SendGate`): nie, während das Vario läuft (unter der Sperre der Sitzung geprüft), höchstens eine zugleich; `start` und der Verlust des Fokus setzen `cancel` und warten nicht. Senden an Base und Abgleich dürfen nebeneinander laufen.
- **Wann:** beim Öffnen der App, bei der Rückkehr in den Vordergrund, nach „Stop“, nach dem Löschen eines Flugs und alle 60 s, solange die App sichtbar und gestoppt ist (Zeitgeber in `app.js`, `forced: false`); „Jetzt abgleichen“ mit `forced: true`.
- `delete_flight` ruft `SkySync::delete_flight`. `set_map_server` ruft `server_changed`.
- Der Ordner `sync` wird wie `transfer` aus dem iOS-Backup genommen (`keep_out_of_backup`).
- **Seite „Konto“** in den Einstellungen unter „ZeroGrid Server“, nur wenn `account_available`:

```
 Konto
 Anmeldename [            ]  Passwort [            ]   [Anmelden]
 [Code scannen]   Einladungscode [          ] Neues Passwort [          ] [Einlösen]
```

```
 Konto
 Alex (alex)
 ✓ abgeglichen vor 2 Minuten                      [Jetzt abgleichen]
 2 Flüge warten noch
 [Abmelden]
```

  - Vor der Anmeldung, wenn `account_claim_count() > 0`, eine Rückfrage auf der Seite (kein `confirm()`, das zeigt auf iOS nichts): „Die 12 Flüge auf diesem Gerät gehören künftig zum Konto ‚Alex‘ und werden mit dem Server abgeglichen.“ mit „Ja“ und „Nein“; „Nein“ meldet nicht an. Der Name steht erst nach der Antwort des Servers fest: die Frage kommt nach der geglückten Prüfung, und „Nein“ meldet das eben angelegte Gerät wieder ab.
  - Stand: „abgeglichen vor …“, „Abgleich läuft …“, „Server nicht erreichbar“, „Bitte Datum und Uhrzeit des Geräts prüfen“, „Dieses Gerät wurde abgemeldet“, „Abgleich nur, wenn Sky gestoppt ist“ (wenn „Jetzt abgleichen“ im Flug getippt wird).
  - „Abmelden“ mit zweitem Tippen innerhalb von 3 s (wie beim Entkoppeln): „Noch einmal tippen: abmelden. Die Flüge bleiben auf diesem Gerät.“
  - Kein Schalter „auch über Mobilfunk“: Sky überträgt nur IGC-Dateien, und die gehen immer.
- **Flugliste:** Mit Konto zeigt jeder Flug ein Zeichen (abgeglichen, wartet, nicht abgeglichen, Problem) neben dem vorhandenen Status „an Base gesendet“. „Nicht abgeglichen“ erklärt sich beim Antippen: „Kein Start erkannt“ bzw. „Datei nicht lesbar“ – „lässt sich einzeln an Base senden“.
- **Löschen** mit Konto, zweites Tippen: „Noch einmal tippen: löscht den Flug überall, auch im Flugbuch in Base.“ Ohne Konto bleibt der Text wie heute.
- Kommt ein Flug vom Server, erscheint er in der offenen Flugliste ohne Neuladen (Ereignis `account-sync`).

- [ ] **Step 1:** Unit-Test der Sperre in `sync.rs` (`refuses_while_running`, `start_cancels_a_round`, `one_round_at_a_time`), nach dem Muster in `send.rs`.
- [ ] **Step 2:** Smoke-Test erweitern: mit `VARIO_SMOKE_SERVER` und neu `VARIO_SMOKE_ACCOUNT=<name>:<passwort>` meldet er sich über die echte Seite an (bestätigt die Rückfrage), wartet auf die Runde, druckt Stand und Zeichen der Flugliste, löscht den aufgezeichneten Flug über die Liste und druckt, dass der Eintrag am Server gelöscht ist; danach „Start“ während einer Runde. Nur mit `HOME` auf einem leeren Wegwerf-Ordner und einem Server im Wegwerf-Ordner.
- [ ] **Step 3:** Schreiben. **Step 4:** Smoke-Test ohne und mit Konto läuft durch (`VARIO_SMOKE_TEST=1 cargo run -p vario-app`), Workspace grün, fmt, clippy.
- [ ] **Step 5:** Commit `Add the account and the synchronisation of flights to Sky`.

### Task 8: Doku, Spec, Übergabe für den Mac

**Files:**
- Modify: `README.md`, `PLAN.md`, `apps/sky/CLAUDE.md`, `docs/superpowers/specs/2026-12-04-konten-touren-abgleich-design.md`
- Create: `docs/superpowers/plans/2026-12-06-uebergabe-fluege-mac.md`

- [ ] **Step 1:** Spec um den Abschnitt „Beim Planen von Meilenstein 4 ergänzt (2026-12-06)“ erweitern: die Liste „Festlegungen von Claude“ am Ende dieses Plans, dazu alles, was beim Bauen anders entschieden wurde. README (Abschnitt Konten und Abgleich: Flüge; welche Ordner zu sichern sind) und `PLAN.md` anpassen; `apps/sky/CLAUDE.md` um `sky-sync` und den Smoke-Test mit Konto.
- [ ] **Step 2:** Übergabe schreiben, nach dem Muster von `2026-12-06-uebergabe-routen-mac.md`. Sie beginnt mit: Sicherung von `~/zerogrid-server` und des Datenordners von Base; Server und Base aus dem Branch als Release bauen (Base migriert beim ersten Start auf Schema 12); das iPhone gleicht nur gegen den echten Server ab. Prüfpunkte mindestens:
  1. Sky baut auf dem Mac ohne Änderung; ohne Konto ist alles wie vorher (aufzeichnen, Liste, an Base senden).
  2. „Konto“ erscheint; Anmelden mit „Code scannen“ aus Base; die Rückfrage nennt die Zahl der Flüge.
  3. Erster Abgleich: jeder Flug, der schon in Base ist, bleibt ein Flug; im Flugbuch ändert sich nichts; es kommt keine Rückfrage, die es vorher nicht gab.
  4. Flüge, die Base aus einer Datei hat und Sky nicht, erscheinen in Skys Liste.
  5. Neuer Flug (oder Simulation): nach „Stop“ erscheint er ohne Zutun in Base.
  6. Flug in Sky löschen → in Base weg; Flug in Base löschen → in Sky weg.
  7. „Start“ während „Jetzt abgleichen“: Sky startet sofort.
  8. App in den Hintergrund und zurück; Server aus: „Server nicht erreichbar“, danach geht es von selbst weiter.
  9. Base → „Konto“ → Geräte: das iPhone steht dort als Sky; dort abmelden → Sky zeigt „Dieses Gerät wurde abgemeldet“, die Flüge bleiben.
  10. Abmelden in Sky, wieder anmelden: nichts doppelt.
  11. Sky-Schalter „Region ausblenden“ und Sprachen der Karte bleiben unberührt (kurzer Blick; offen aus früheren Vorhaben).
- [ ] **Step 3:** Commit `Document the synchronisation of flights and hand over the Sky test`.
- [ ] **Step 4:** Abschließende Durchsicht des ganzen Branches, eine Runde Korrekturen. Dann **anhalten**: dem Nutzer zeigen, nach dem Push des Branches fragen (der Mac braucht ihn), Test auf Mac und iPhone abwarten. Kein Merge ohne seinen Test.

---

## Festlegungen von Claude zum Gegenlesen

1. **Der Track eines Flugs wird nie übertragen.** Am Server liegen die IGC-Dateien und der Flugbuch-Eintrag; jede Base bildet Track und Flugdaten selbst aus der gewählten Datei. Trail sieht Flüge weiterhin nicht.
2. **Nur „Löschen“ in Sky löscht überall.** Verschwindet eine Datei am Handy anders (Dateien-App, Backup), holt Sky sie wieder.
3. **Löschen in Base löscht den Flug auch am Handy**, nicht nur umgekehrt (überall derselbe Stand); die Rückfrage in Base sagt das.
4. **Löscht Sky eine von mehreren Aufzeichnungen eines Flugs, bleibt der Flug** mit der anderen; mit der letzten geht er samt Flugbuch-Eintrag, außer er ist von Hand eingetragen.
5. **Alte Löschungen gelten nicht nachträglich:** Ein Flug, der vor diesem Meilenstein in Base gelöscht wurde und dessen Datei noch in Sky liegt, kommt beim ersten Abgleich in Base zurück und muss noch einmal gelöscht werden (dieselbe Regel wie bei Touren und Routen).
6. **Sky holt alle Aufzeichnungen des Kontos**, auch solche, die Base aus einer Datei eines anderen Geräts importiert hat.
7. **Sky hat keinen Schalter „auch über Mobilfunk“** (anders als im Entwurf): Es überträgt nur IGC-Dateien, und die gehen immer.
8. **Abmelden in Sky lässt alle Flüge auf dem Gerät**; danach kann sich auch ein anderes Konto anmelden, mit Rückfrage. (In Trail geht ein anderes Konto erst nach dem Löschen.)
9. **Ein neuer Flug bekommt eine Kennung, die aus seiner Aufzeichnung folgt**, damit zwei Bases desselben Kontos nicht zwei Flüge aus derselben Datei machen.
10. **Fotos und Notizen an Flügen werden jetzt abgeglichen** (zwischen Bases; bisher ausgelassen).
11. **Das Startguthaben des Flugbuchs wird nicht abgeglichen** (Einstellung); auf einer neuen Base ist es neu einzutragen.
12. **Dieselbe IGC-Datei in zwei Konten auf einem Rechner** bleibt nicht möglich (offen aus Meilenstein 1): Beim zweiten Konto erscheint ein Eintrag mit Problem, verloren geht nichts. Die Zerlegung der Kennungen je Besitzer brauchte einen Umbau der Tabelle und lohnt für diesen Fall nicht.
13. **Der Server bleibt unverändert**; er muss für diesen Meilenstein nicht neu gebaut werden.
14. **Beim ersten Start der neuen Version holt jedes Gerät einmal alles neu** (wie bei den Routen); das lädt keine Datei neu.
15. **Sky gleicht alle 60 s ab, solange es offen und gestoppt ist**, sonst bei Öffnen, Rückkehr, „Stop“ und Löschen; nie im Flug.
