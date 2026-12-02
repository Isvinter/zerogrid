# Flüge aus Sky an Base senden (Meilenstein 2) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Sky koppelt sich mit Base und sendet seine IGC-Dateien über das Heimnetz. Base nimmt sie wie einen Datei-Import ins Flugbuch auf.

**Architecture:** `wire.rs`, `client.rs` und `TransferError` ziehen aus `core-app` in die neue Crate `core-transfer`. Dort entsteht auch der kleine Ablauf für Sky (`flight_out`): Kopplung und Status liegen in JSON-Dateien, eine Datenbank gibt es nicht. Base bekommt die Upload-Art `flight` und einen Abgleich `GET flights/<id>`. Der Import läuft in der vorhandenen Warteschlange über `import_flight_in`. Sky ruft `flight_out` über Tauri-Befehle auf. Das Testprogramm `tour-send --sky` macht dasselbe auf Linux.

**Tech Stack:** Rust (ureq, hmac, sha2, uuid, serde_json, alle im Workspace), Tauri 2 (Sky: HTML/JS, Base: TypeScript/Vite), Swift nur im Plugin `vario-sensors` (Mac).

**Spec:** `docs/superpowers/specs/2026-12-01-fluege-sky-nach-base-design.md`, Abschnitte „`core-transfer` und Empfang in Base“, „Sky“, das Gesendete aus „Derselbe Flug und gelöschte Flüge“, Meilenstein 2 und „Prüfung“ (Übertragung, Sky). Meilenstein 1 ist gemergt (PR #22). Er liefert `App::import_flight_bytes`, `FlightImport`, `FlightMode` und `recording_id`.

## Global Constraints

- Code, Kommentare und Commits auf Englisch. Sichtbare Texte auf Deutsch: in Base in `apps/base/ui/src/i18n/de.ts`, in Sky direkt in `apps/sky/ui/`.
- Keine neue Abhängigkeit von außen. `core-transfer` nutzt nur Workspace-Crates. Es kennt weder Datenbank noch Touren und muss für iOS und Android kompilieren.
- Das Protokoll bleibt bei `VERSION = 1`. Für Touren ändert sich nichts. Trail mit dem bisherigen Build muss weiter senden können. Alle vorhandenen Tests bestehen und ziehen höchstens mit um.
- Die FFI-Schnittstelle für Trail (`core-ffi`) bleibt gleich. Pfade wie `core_app::wire::…` und `core_app::TransferError` bleiben über Re-Exports gültig.
- Die Kennung einer Aufzeichnung ist `recording_id(sha256)`: UUID Version 8 aus den ersten 16 Bytes. Der Test mit dem festen Wert zieht mit um.
- Eine IGC-Datei darf höchstens **16 MiB** groß sein (`MAX_IGC_BYTES`). Gesendet wird in Stücken bis `MAX_CHUNK` (4 MiB).
- Sky sendet nur gestoppt, nur fertige Dateien und nie versteckte Sitzungsdateien (`.session-*`). Vario, Ton, Warnungen und Aufzeichnung dürfen durch das Senden nicht gestört werden.
- Sky speichert Kopplung und Status **nicht** im Dokumente-Ordner. Der Schlüssel kommt nicht ins iCloud-Backup. Geschrieben wird über eine temporäre Datei mit `sync_all`, Umbenennen und Sync des Ordners.
- Sky meldet sich als `<Gerätename> (Sky)`. Ein Sky hat höchstens eine gekoppelte Base.
- Testflüge sind erfunden und liegen im Atlantik bei 45,5° N, 20° W. Dateien aus `~/.zerogrid-flugtest/` kommen weder ins Repository noch in Tests oder Protokolle.
- Selbsttests laufen nur mit `T=$(mktemp -d); OUTDOOR_DATA_DIR="$T" OUTDOOR_DATA="$T/data"`. Port 8765 kann von der laufenden Base des Nutzers belegt sein. Diese Base wird nicht angefasst.
- Nach Änderungen an der Oberfläche von Base: `(cd apps/base/ui && pnpm build)`.
- Prüfen: `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, `cargo test -p vario-app`.
- Branch `feature/sky-send` von `main`. Nach Task 8 anhalten und zeigen (Linux-Teil). Task 9 ist die Übergabe für den Mac. Gepusht wird erst nach Rückfrage, dann mit PR. Über den Merge entscheidet der Nutzer.

## Review Focus

1. **Base hat eine neue Adresse** (DHCP): Sky versucht nach der gekoppelten Adresse die Kartenadresse, wie Trail. Test in Task 4: `falls_back_to_the_map_address`.
2. **Dieselbe Datei zweimal in Sky**, etwa als Kopie unter anderem Namen: Beide haben dieselbe Kennung und denselben Status, gesendet wird nur einmal. Test in Task 3: `copies_share_one_status`, in Task 4: `a_copy_is_not_sent_twice`.
3. **Base spielt eine ältere Datenbank zurück**, nachdem Sky gesendet hat: Sky zeigt „gesendet“. „An Base senden“ beim einzelnen Flug gleicht trotzdem ab und sendet wieder. Test in Task 4: `single_send_repairs_a_lost_flight`.
4. **Kopplung mit einer anderen Base**: Status gilt je Base. Nach dem Wechsel sind die Flüge für die neue Base „nicht gesendet“, nach dem Zurückwechseln wieder „gesendet“. Test in Task 3: `status_is_kept_per_base`.
5. **Datei ändert sich nach dem Senden** (in der Dateien-App ersetzt): neue Kennung, also „nicht gesendet“. Der alte Eintrag stört nicht. Test in Task 3: `status_follows_the_content`.

---

### Task 1: Crate `core-transfer`

**Files:**
- Create: `crates/core-transfer/Cargo.toml`, `crates/core-transfer/src/lib.rs`, `crates/core-transfer/src/error.rs`
- Move: `crates/core-app/src/transfer/wire.rs` → `crates/core-transfer/src/wire.rs`, `crates/core-app/src/transfer/client.rs` → `crates/core-transfer/src/client.rs`
- Modify: `Cargo.toml` (Workspace-Abhängigkeit `core-transfer`), `crates/core-app/Cargo.toml`, `crates/core-app/src/error.rs`, `crates/core-app/src/transfer/mod.rs`, `send.rs`, `outbox.rs`, `crates/core-app/src/flights/import.rs` (nur `recording_id`), `crates/core-app/src/receive/*.rs` (nur `use`)

**Interfaces:**
- Produces: `core_transfer::{wire, client, TransferError, recording_id}`. Davon `pub` (vorher `pub(super)`): `client::{Client, Peer, Patience, Stop, Failure, SendControl, PROOF_AGE, error_of, origin}`, `Client::{new, post, request, proven_address}`, `Patience::{new, despite_cancel, limited, check, sleep}`, `Failure::is_refusal`.
- Produces: `core_transfer::client::{DEFAULT_RETRY_DELAYS: [Duration; 3] = 1 s, 2 s, 4 s; DEFAULT_POLL: Duration = 1 s}`. `Sending::default` in core-app nutzt sie.
- Produces: `TransferError::BaseOutdated` mit Code `"transfer_base_outdated"` (Base kennt die Art `flight` nicht).
- Produces: `wire::BeginUpload { kind, item_id, size, sha256, name: Option<String> }`, mit `#[serde(default, skip_serializing_if = "Option::is_none")]` für `name`. `wire::KIND_TOUR = "tour"`, `wire::KIND_FLIGHT = "flight"`, `wire::flight_target(id: Uuid) -> String` = `"/transfer/v1/flights/<id>"`.
- `wire::Secret::random`, `wire::random_bytes`, `wire::random_id` und `PairCode::parse` geben `Result<_, TransferError>` zurück (Zufall: `Internal`, Code: `PairCode`). Die Aufrufer in core-app wandeln über `From`.
- `core_app` behält: `pub use core_transfer::wire;` in `transfer/mod.rs` und im Crate-Root wie bisher, `pub use core_transfer::TransferError;` in `error.rs`, `pub use core_transfer::recording_id;` in `flights`, `impl From<Failure> for AppError` in `send.rs`.

- [ ] **Step 1: Crate anlegen und Dateien mit `git mv` verschieben.** `Cargo.toml` der Crate mit `getrandom, hmac, serde, serde_json, sha2, thiserror, ureq, uuid` (alle `workspace = true`) und `[lints] workspace = true`. `recording_id` samt Test `recording_id_is_fixed` zieht von `flights/import.rs` nach `core-transfer/src/lib.rs`.
- [ ] **Step 2: Den Test für den neuen Fehler schreiben** in `crates/core-transfer/src/error.rs`:

```rust
#[test]
fn codes_are_stable() {
    assert_eq!(TransferError::BaseOutdated.code(), "transfer_base_outdated");
    assert_eq!(TransferError::Unreachable.code(), "transfer_unreachable");
}
```

und in `wire.rs`:

```rust
#[test]
fn a_begin_without_name_is_read_and_written_as_before() {
    let old = r#"{"kind":"tour","item_id":"6f9c1b8e-0000-4000-8000-000000000001","size":5,"sha256":"<64 hex>"}"#;
    let begin: BeginUpload = serde_json::from_str(old).unwrap();
    assert_eq!(begin.name, None);
    assert!(!serde_json::to_string(&begin).unwrap().contains("name"));
}
```

- [ ] **Step 3: `cargo test -p core-transfer` ausführen.** Erwartet: FAIL, denn `BaseOutdated` und `name` fehlen.
- [ ] **Step 4: `TransferError` (mit `code()`) nach `core-transfer/src/error.rs` verschieben, `BaseOutdated` ergänzen, `name` und die Konstanten in `wire.rs` ergänzen, Sichtbarkeiten wie oben, core-app auf die neuen Pfade umstellen.** In `core-ffi` bekommt `BaseOutdated` dieselbe Behandlung wie `Version`, falls dort `match` vollständig sein muss.
- [ ] **Step 5: Alles prüfen.** `cargo test --workspace` (ohne neue Fehler, die Zahl der Tests bleibt bis auf die zwei neuen gleich) und `cargo clippy --workspace --all-targets -- -D warnings`. `cargo check -p core-transfer --target aarch64-apple-ios` geht hier nicht (C-Toolchain fehlt); das prüft die CI.
- [ ] **Step 6: Commit** `Move the transfer protocol and client into core-transfer`

---

### Task 2: Base nimmt Flüge an

**Files:**
- Modify: `crates/core-app/src/receive/uploads.rs`, `receive/import.rs`, `receive/mod.rs`, `crates/core-app/src/flights/import.rs`, `flights/files.rs`
- Test: `crates/core-app/tests/receive_flights.rs` (neu), Hilfen aus `tests/receive_uploads.rs` übernehmen

**Interfaces:**
- Consumes: Task 1 (`KIND_FLIGHT`, `flight_target`, `recording_id`, `BeginUpload::name`).
- Produces für Geräte: `GET /transfer/v1/flights/<recording_id>` → `CompareReply { state }` mit `New`, `Complete` oder `Deleted` (nie `Updates`). `POST uploads` mit `kind: "flight"`.
- Produces für die Oberfläche: `Question { …, item: ItemKind, start_ms: Option<i64> }` mit `pub enum ItemKind { Tour, Flight }` (serde `snake_case`). Bei Flügen ist `tour_id` die Kennung der Aufzeichnung, `name` ist `None` und `start_ms` gesetzt.
- Produces: `TransferEvent::FlightReceived { recording: Uuid, flight: Option<Uuid>, start_ms: i64, device: String }`. `flight: None` heißt, dass die Aufzeichnung auf die Frage „derselbe Flug?“ wartet.
- Produces (Tests): `#[doc(hidden)] pub fn Receiver::set_flights_refused(&self, refused: bool)`. Dann antwortet Base wie eine Version ohne Flüge: unbekannter Endpunkt (`404 not_found`), `kind: "flight"` wird mit `400 bad_request` abgelehnt.
- Produces: `files::make_lasting(data_dir: &Path, id: Uuid) -> Result<(), AppError>`, synchronisiert die Datei und ihren Ordner.

Regeln:
- **Abgleich:** `Complete` nur, wenn die Aufzeichnung lebt, ihr Original sich laden lässt (`files::load`) und `make_lasting` gelingt. Gelöscht heißt `Deleted`. Alles andere, auch ein fehlendes Original, ist `New`. Dann sendet Sky, und der Import repariert.
- **Beginn:** `item_id` muss `recording_id(sha256)` sein und `0 < size <= MAX_IGC_BYTES`, sonst `400 bad_request`. Speicherplatz wie bei Touren (`check_space`).
- **Import** (Zweig nach `row.kind` in `import()`): `check_bytes`, Datei lesen, Modus `Recreate`, wenn die Antwort „ja“ gespeichert ist, sonst `Default`. Dann `import_flight_in(shared, &bytes, name, mode)` mit dem Namen aus dem Upload, ohne Namen `"<recording_id>.igc"`. Den Namen in `UploadRow` als Teil von `state_json` speichern, die Tabelle bleibt gleich. Ergebnis:
  - `Imported { flight }` → `Done { missing: 0 }` und `FlightReceived { flight: Some(..) }`
  - `Waiting { recording }` → `Done { missing: 0 }`, `FlightReceived { flight: None }` und `Questions`. **Sky wartet nicht auf diese Frage.**
  - `Known { .. }` → `Done { missing: 0 }`, kein Ereignis
  - `Deleted { start_ms, .. }` → Frage `QuestionKind::Deleted`, Zustand `Waiting`. „Nein“ → `DeletedInBase`, „Ja“ → noch einmal mit `Recreate`
- Lesefehler der Datei (`FlightRecording`, `FlightTooLarge`) gelten als beschädigt (`Failure::damaged`, keine zweite Frage) und tragen den Code des `AppError`.
- `Asked` speichert `marks: Option<TourMarks>` (`#[serde(default)]`) und `start_ms: Option<i64>` (`#[serde(default)]`). Gespeicherte Fragen zu Touren lassen sich weiter lesen.
- **Mitgenommen aus Meilenstein 1:** (a) Bei `Known` ruft `import_flight_in` erst `files::make_lasting` auf. Scheitert das, gibt es einen Fehler und kein `Known`. (b) `pilot`, `glider` und `device` aus der Datei werden in `new_row` auf `MAX_NAME_CHARS` gekürzt. (c) Ein Flug-Upload im Zustand `Waiting` bleibt mit seiner Datei erhalten, bis die Frage beantwortet ist, auch über `PARTIAL_MS` hinaus und nach einem Neustart.

- [ ] **Step 1: Tests schreiben** in `tests/receive_flights.rs`. Jeder Test hat eine echte `App` als Base und sendet über `Receiver::answer` mit den Hilfen aus `receive_uploads.rs`. Die IGC-Dateien kommen aus den erfundenen Testdateien von Meilenstein 1 (`crates/core-app/tests/flights_import.rs`).
  - `compare_says_new_complete_and_deleted`: unbekannt → `new`, nach `import_flight_bytes` → `complete`, nach `delete_track` → `deleted`, nach Löschen der Originaldatei auf der Platte → `new`
  - `a_sent_flight_is_imported_like_a_file`: Beginn, ein Stück, Ende, `wait_idle`. Danach ist `state` gleich `done` und `tours_overview` enthält den Flug. Es kam genau ein `FlightReceived` mit `flight: Some` und dem `device` des Geräts
  - `a_wrong_id_or_size_is_refused`: `item_id` einer anderen Datei → 400; `size = MAX_IGC_BYTES + 1` → 400; Inhalt mit anderer SHA-256 → `failed`, kein Flug
  - `a_damaged_file_fails_without_question`: Datei ohne Datum → `failed` mit Code `flight_no_date`, keine Frage
  - `same_flight_does_not_make_the_device_wait`: zweite Aufzeichnung, die sich überschneidet → `done`, `FlightReceived { flight: None }`, `flight_questions` hat einen Eintrag
  - `a_deleted_flight_is_asked_about`: Flug importieren, löschen, Datei senden → `waiting`, `questions()` enthält `item: flight` und `start_ms`. „Nein“ → `deleted_in_base`, kein Flug. Dasselbe mit „Ja“ → `done`, neuer Flug ohne die alten Eingaben
  - `a_waiting_flight_upload_survives_clean_up_and_restart`: Frage offen, `clean_up(now + PARTIAL_MS + 1)`, App neu öffnen, „Ja“ → Flug angelegt
  - `restart_during_import_makes_one_flight`: Upload bis `Importing` mit `receiver_without_imports`, App neu öffnen und `receiver` starten → ein Flug; denselben Upload noch einmal senden → `done`, weiter ein Flug
  - `known_needs_a_lasting_file`: Unit-Test in `flights/import_tests.rs` mit einer Testklappe, die `make_lasting` scheitern lässt → Fehler statt `Known`
  - `long_header_fields_are_cut`: Pilot mit 1000 Zeichen → gespeichert 200
  - `an_older_base_refuses_flights`: `set_flights_refused(true)` → Abgleich `404 not_found`, Beginn `400 bad_request`
  - `trail_and_sky_send_at_the_same_time`: zwei gekoppelte Geräte, eines sendet eine Tour, das andere einen Flug, beide `done`
- [ ] **Step 2: `cargo test -p core-app --test receive_flights` ausführen.** Erwartet: FAIL (Endpunkt unbekannt).
- [ ] **Step 3: Umsetzen** wie in den Regeln oben. `Endpoint::CompareFlight(Uuid)` für `("GET", ["flights", id], None)`. `last_of` bleibt nur für Touren.
- [ ] **Step 4: Tests ausführen.** `cargo test -p core-app` muss vollständig grün sein, `receive_import.rs` und `receive_uploads.rs` unverändert.
- [ ] **Step 5: Commit** `Receive flights from devices and ask before re-creating a deleted one`

---

### Task 3: Was Sky speichert (`flight_out::store`)

**Files:**
- Create: `crates/core-transfer/src/flight_out/mod.rs`, `crates/core-transfer/src/flight_out/store.rs`

**Interfaces:**
- Produces:

```rust
pub struct PairedBase { pub base_id: Uuid, pub address: String, pub paired_at_ms: i64 }

#[serde(rename_all = "snake_case")]
pub enum FlightSendStatus { NotSent, Sent, ConfirmInBase, DeletedInBase }

pub struct FlightTransfer {
    pub file_name: String,
    pub recording_id: Option<Uuid>,   // None: unreadable or too large
    pub status: FlightSendStatus,
    pub sendable: bool,               // readable and at most MAX_IGC_BYTES
    pub in_batch: bool,               // sendable && NotSent && takeoff_detected
}

pub struct FlightFile { pub path: PathBuf, pub takeoff_detected: bool, pub readable: bool }

pub struct FlightOutbox { /* dir */ }
impl FlightOutbox {
    pub fn open(dir: &Path) -> FlightOutbox;
    pub fn paired(&self) -> Option<PairedBase>;
    pub fn statuses(&self, flights: &[FlightFile]) -> Vec<FlightTransfer>;
}
```

- Intern (`pub(crate)`): `Pairing { base_id, device_id, key: [u8; 32], address, paired_at_ms }`, `Entry { status, upload: Option<UploadRef { id, size, sha256 }> }`, `installation_id() -> Result<Uuid, TransferError>`, `pairing()`, `set_pairing(Option<Pairing>)`, `entry(base, recording)`, `change_entry(base, recording, f)`.

Dateien im Ordner `dir` (Sky: `app_data_dir()/transfer`):
- `installation.json` `{ "installation_id": "<uuid>" }`, entsteht beim ersten Bedarf und bleibt auch nach dem Entkoppeln.
- `pairing.json` `{ "base_id", "device_id", "key": "<hex>", "address", "paired_at_ms" }`.
- `status.json` `{ "version": 1, "bases": { "<base_id>": { "<recording_id>": { "status": "sent", "upload": null } } } }`.

Jede Änderung schreibt die ganze Datei über `<name>.<uuid>.part` mit `sync_all`, Umbenennen und Sync des Ordners. Ein `Mutex` im `FlightOutbox` hält Lesen und Ändern zusammen. Eine Datei, die sich nicht lesen lässt, gilt als leer: beim Status bleibt dann nur der Status weg, bei der Kopplung ist Sky ungekoppelt. Übrig gebliebene `.part`-Dateien entfernt `open`. Die Kennung kommt aus `recording_id(sha256(Inhalt))`. Dateien über `MAX_IGC_BYTES` werden nicht gelesen.

- [ ] **Step 1: Tests schreiben** (Unit-Tests in `store.rs`, Ordner unter `std::env::temp_dir()` mit eigener UUID):
  - `status_survives_reopening`
  - `copies_share_one_status`: zwei Namen, gleicher Inhalt → gleiche `recording_id`, gleicher Status
  - `status_follows_the_content`: Inhalt geändert → `NotSent`
  - `status_is_kept_per_base`: Status für Base A, Kopplung auf B → `NotSent`, zurück auf A → `Sent`
  - `a_damaged_status_file_loses_only_the_status`: `status.json` mit Müll → alle `NotSent`, Kopplung bleibt, nächste Änderung schreibt gültiges JSON
  - `a_damaged_pairing_file_means_not_paired`
  - `in_batch_needs_takeoff_and_not_sent`: ohne Start → `in_batch == false`, `sendable == true`; nicht lesbar → `sendable == false`
  - `too_large_files_are_not_sendable`
  - `left_over_parts_are_removed`
  - `nothing_is_written_into_the_flights_folder`: nach allen Änderungen liegt im Flug-Ordner keine neue Datei
- [ ] **Step 2: `cargo test -p core-transfer flight_out` ausführen.** Erwartet: FAIL.
- [ ] **Step 3: `store.rs` umsetzen.**
- [ ] **Step 4: Tests ausführen.** Erwartet: PASS.
- [ ] **Step 5: Commit** `Keep Sky's pairing and the status of its flights in files of their own`

---

### Task 4: Senden aus Sky (`flight_out::send`)

**Files:**
- Create: `crates/core-transfer/src/flight_out/send.rs`
- Test: `crates/core-share/tests/flight_send.rs` (neu; echte Base als `App` mit `ShareServer`, Proxy aus `tests/common`). `core-share` bekommt `core-transfer` als Abhängigkeit.

**Interfaces:**
- Consumes: Task 1 (`Client`, `Patience`, `SendControl`, `error_of`, `origin`), Task 2 (Endpunkte), Task 3 (`FlightOutbox`).
- Produces:

```rust
pub enum FlightPhase { Comparing, Uploading, Importing }
pub struct FlightProgress { pub file_name: String, pub index: usize, pub total: usize,
                            pub phase: FlightPhase, pub done_bytes: u64, pub total_bytes: u64 }
pub struct SentFlight { pub file_name: String, pub status: FlightSendStatus, pub error: Option<String> }
pub struct FlightSummary { pub flights: Vec<SentFlight>, pub stopped: Option<String> }

impl FlightOutbox {
    pub fn pair(&self, code: &str, device_name: &str, control: &SendControl) -> Result<PairedBase, TransferError>;
    pub fn unpair(&self) -> Result<(), TransferError>;             // Busy while sending
    pub fn send(&self, flights: &[FlightFile], batch: bool, map_source: Option<&str>,
                control: &SendControl, progress: &mut dyn FnMut(FlightProgress))
                -> Result<FlightSummary, TransferError>;
    pub fn refresh_waiting(&self, map_source: Option<&str>, control: &SendControl)
                -> Result<bool, TransferError>;
    #[doc(hidden)] pub fn set_timing(&self, retry_delays: Vec<Duration>, poll: Duration, proof_age: Duration);
}
```

Ablauf für jede Datei, immer eine nach der anderen. Die Schritte sind wie bei `core-app/src/transfer/send.rs`, nur ohne Paket:
1. Datei lesen. Ist sie nicht `sendable`, gibt es einen Fehler in ihrem `SentFlight` und es geht weiter. Im Batch wird übersprungen, was nicht `in_batch` ist.
2. Gibt es `upload` im Eintrag: `GET uploads/<id>`. Bei `Receiving` geht es mit den Stücken weiter, bei `Importing` wird abgefragt. Dann `Done` → `Sent`, `Waiting` → `ConfirmInBase`, `DeletedInBase` → `DeletedInBase`. Bei `Superseded`, `Failed` oder `404` wird der Upload vergessen; bei `Failed` gibt es zusätzlich einen Fehler mit dessen Code.
3. Abgleich `GET flights/<id>`. `Complete` → `Sent`. `Deleted` → im Batch `DeletedInBase` und fertig, einzeln weiter zu 4 (Base fragt dann). `New` → 4. Antwortet Base mit `404 not_found` → `TransferError::BaseOutdated`, das Senden hört auf.
4. `POST uploads` mit `kind: "flight"` und dem Dateinamen. Die Upload-Kennung wird gespeichert, **bevor** das erste Stück geht. Dann die Stücke (`PUT …?offset=`), `finish` und Abfragen im Takt `poll`, bis das Ergebnis da ist.
- Fehler der Verbindung, der Kopplung oder des Speicherplatzes (`stops_batch` wie bei Trail) beenden das Senden. Fehler einer einzelnen Datei (`Rejected`, `Internal`, `Failed`) nicht.
- `control.cancel()`: Ein Upload, der noch `Receiving` ist, wird mit `DELETE uploads/<id>` beendet. `control.pause()` hört nur auf, beim nächsten Senden geht es weiter. Dasselbe gilt für das Ende der Wartezeit.
- Adressen: zuerst die gekoppelte. Weicht `origin(map_source)` ab, kommt sie als zweite dazu. Antwortet Base dort, wird diese Adresse gespeichert.
- Es sendet immer nur einer. Läuft schon ein Senden, gibt es `Busy`. `refresh_waiting` fragt nur Einträge mit `ConfirmInBase` ab und tut nichts, solange gesendet wird.

- [ ] **Step 1: Tests schreiben** in `crates/core-share/tests/flight_send.rs`:
  - `pairs_and_sends_one_flight`: `share-serve`-Kopplung mit `ShareServer`, `pair` mit `"Testphone (Sky)"`. In `receiver.devices()` steht dieser Name. `send` mit einem Flug → `Sent`, Base hat den Flug
  - `batch_skips_sent_unconfirmed_and_deleted`: drei Dateien (gesendet, ohne Start, in Base gelöscht) und eine neue → nur die neue geht, die gelöschte wird `DeletedInBase`, keine Frage in Base
  - `single_send_of_a_deleted_flight_asks_in_base`: → `ConfirmInBase`. Nach „Ja“ in Base macht `refresh_waiting` daraus `Sent`. Nach „Nein“ wird es `DeletedInBase`
  - `single_send_repairs_a_lost_flight`: Status `Sent`, Base hat den Flug nicht (neue Base-App mit derselben Kennung) → Abgleich `new`, gesendet, `Sent`
  - `a_copy_is_not_sent_twice`: zwei Namen, gleicher Inhalt → ein Upload
  - `a_lost_answer_after_storing_does_not_duplicate`: Der Proxy verliert die Antwort auf `finish`. Nächstes Senden → `Sent`, Base hat einen Flug
  - `resumes_after_pause_and_restart`: Mit `pause` nach dem ersten Stück einer Datei über 4 MiB (erfundener langer Flug) aufhören, `FlightOutbox` neu öffnen, wieder senden → setzt beim gespeicherten Offset fort. Der Proxy zählt die Bytes
  - `cancel_deletes_the_upload_in_base`
  - `base_restart_during_import`: Base wird zwischen `finish` und Ergebnis neu gestartet → `Sent`, ein Flug
  - `an_older_base_asks_for_an_update`: `set_flights_refused(true)` → `TransferError::BaseOutdated`, Status bleibt `NotSent`
  - `content_errors_go_on_with_the_next`: eine Datei ohne Datum (`HFDTE` fehlt; Base lehnt sie mit `flight_no_date` ab) und eine gute → erste mit diesem Fehler, zweite `Sent`, `stopped == None`
  - `connection_errors_stop`: Base aus → `stopped == Some("transfer_unreachable")` nach der ersten Datei
  - `falls_back_to_the_map_address`: gekoppelte Adresse tot, `map_source` zeigt auf Base → `Sent`, `paired().address` ist danach die Kartenadresse
  - `trail_and_sky_paired_together`: dieselbe Base, Trail (`App`) und Sky (`FlightOutbox`) gekoppelt, beide senden → zwei Geräte, Tour und Flug in Base
  - `wrong_base_is_refused`: Kopplung mit Base A, an der Adresse antwortet Base B → `WrongBase`, nichts gesendet
  - `a_failed_pairing_keeps_the_old_one`: gekoppelt mit A, Kopplung mit abgelaufenem Code von B → `PairExpired`, `paired()` ist weiter A
- [ ] **Step 2: `cargo test -p core-share --test flight_send` ausführen.** Erwartet: FAIL.
- [ ] **Step 3: `send.rs` umsetzen.** Die Zahl der Versuche und Rückschläge wie in `core-app` (`ATTEMPTS = 4`, `SETBACKS = 3`).
- [ ] **Step 4: Tests ausführen**, dazu `cargo test -p core-share` und `cargo test -p core-app --test receive_flights`. Erwartet: PASS.
- [ ] **Step 5: Commit** `Send Sky's flights to Base and follow up on questions there`

---

### Task 5: `tour-send --sky`

**Files:**
- Modify: `crates/core-share/src/bin/tour-send.rs`, `README.md` (Abschnitt der Testprogramme)

**Interfaces:**
- Consumes: Task 4.
- Aufruf: `tour-send --data <dir> --sky [--pair <code>] [--flight <file.igc>]… [--send-all] [--stop-after <bytes>]`. Mit `--sky` ist `<dir>/sky` der Ordner von `FlightOutbox`. Der Gerätename ist `"tour-send (Sky)"`. `--flight` sendet einzeln, `--send-all` alle angegebenen als Batch. `--import` ist mit `--sky` nicht erlaubt. Der Code geht auch hier über `ZEROGRID_PAIR_CODE`. Ausgabe je Datei: `<name>: <status>[ (<error>)]`.

- [ ] **Step 1: Tests für die Argumente schreiben** (vorhandene `parse_args`-Tests erweitern): `--sky --flight a.igc --flight b.igc` ergibt zwei Dateien. `--sky --import x.zip` ist ein Fehler. `--flight` ohne `--sky` ist ein Fehler.
- [ ] **Step 2: Test ausführen.** Erwartet: FAIL.
- [ ] **Step 3: Umsetzen.**
- [ ] **Step 4: Von Hand prüfen.** In `T=$(mktemp -d)` `share-serve --pair` auf einem freien Port starten, dann `tour-send --data "$T/phone" --sky --pair … --flight <erfundene Datei>`. Erwartet: `…: sent`. Ein zweiter Aufruf ergibt wieder `sent` und keinen zweiten Flug.
- [ ] **Step 5: Commit** `Let tour-send act as Sky and send IGC files`

---

### Task 6: Base zeigt gesendete Flüge und Fragen dazu

**Files:**
- Modify: `apps/base/src-tauri/src/events.rs`, `transfer.rs`, `selftest.rs`, `apps/base/ui/src/incoming.ts`, `api.ts`, `flight-log.ts` (nur das Ansteuern einer Frage), `i18n/de.ts`, `README.md`

**Interfaces:**
- Consumes: Task 2 (`TransferEvent::FlightReceived`, `Question.item`, `Question.start_ms`).
- Texte (de):
  - `incoming.flight_received`: „Flug vom {date} von „{device}“ empfangen“, mit Knopf **Anzeigen**. Er öffnet den Flug im Flugbuch (Filter „Flüge“). Ist `flight` gleich `null`, führt er zur wartenden Frage „Derselbe Flug?“ über der Liste.
  - `incoming.question.flight_deleted`: „Der Flug vom {date} von „{device}“ wurde in Base gelöscht. Neu anlegen?“ mit „Neu anlegen“ und „Nein“.
- Datum mit Uhrzeit aus `start_ms`, formatiert wie im Flugbuch.

- [ ] **Step 1: Selbsttest erweitern.** `OUTDOOR_SELFTEST_TRANSFER` sendet nach der Tour zusätzlich einen erfundenen Flug mit einem `FlightOutbox` im selben Prozess. Mit echten Mausereignissen wird **Anzeigen** geklickt. Geprüft wird, dass der Flug ausgewählt und das Höhenprofil sichtbar ist. Dann wird der Flug gelöscht und noch einmal gesendet; die Frage erscheint, „Nein“ wird geklickt. Ausgabe im JSON: `flight_received`, `flight_shown`, `flight_question`.
- [ ] **Step 2: Selbsttest ausführen.** Erwartet: FAIL (`flight_received: false`).
- [ ] **Step 3: Umsetzen**, dann `(cd apps/base/ui && pnpm build)`.
- [ ] **Step 4: Alle Selbsttests aus dem README mit eigenem Datenordner ausführen.** Erwartet: alle grün, der neue mit drei `true`.
- [ ] **Step 5: README ergänzen.** Flüge von Sky, die Frage zu gelöschten Flügen, die neue Geräteart in der Liste.
- [ ] **Step 6: Commit** `Show flights sent from Sky in Base and ask about deleted ones`

---

### Task 7: Sky: Befehle, Sperre und Speicherort

**Files:**
- Create: `apps/sky/src-tauri/src/send.rs`
- Modify: `apps/sky/src-tauri/Cargo.toml` (`core-transfer.workspace = true`), `apps/sky/src-tauri/src/lib.rs`, `apps/sky/plugins/vario-sensors/src/lib.rs`, `apps/sky/src-tauri/capabilities/default.json` (falls nötig)

**Interfaces:**
- Consumes: Task 3 und 4.
- Plugin (Rust-Seite; Swift folgt in Task 9): `VarioSensors::device_name() -> Result<String, String>` (mobil `"deviceName"`, Desktop: `$HOSTNAME`, sonst `"Computer"`) und `VarioSensors::exclude_from_backup(path: &Path) -> Result<(), String>` (mobil `"excludeFromBackup"` mit `{ "path": … }`, Desktop: nichts).
- Tauri-Befehle (Ereignis `flight-send` mit `FlightProgress` und am Ende `{ "summary": FlightSummary }`):
  - `paired_base() -> Option<PairedBase>`
  - `scan_pair_code() -> QrScan`: nimmt nur `zerogrid://pair?…` an. `scan_map_source` lehnt umgekehrt solche Codes mit `"Das ist ein Kopplungscode. Bitte „Mit Base koppeln“ nutzen."` ab.
  - `pair_base(code: String) -> PairedBase`, `unpair_base()`
  - `flight_transfers() -> Vec<FlightTransfer>`, aus `flights::list` (nur sichtbare Dateien) und `FlightOutbox::statuses`
  - `send_flights(file_names: Vec<String>, batch: bool)`: kehrt sofort zurück, das Senden läuft auf einem eigenen Thread
  - `cancel_send()` und `refresh_flight_transfers() -> bool`. Letzteres ruft `refresh_waiting` nur auf, wenn Sky gestoppt ist
- `struct SendGate` in `send.rs`: `begin(&self, running: bool) -> Result<Arc<SendControl>, &'static str>` lehnt ab, wenn das Vario läuft (`"Senden geht nur, wenn Sky gestoppt ist."`) oder schon gesendet wird. `pause_for_start(&self)` ruft `pause()` am laufenden Senden auf und kehrt sofort zurück. `end(&self)`.
- Der Befehl `start` ruft als Erstes `gate.pause_for_start()` auf. Geht die App in den Hintergrund (`WindowEvent::Focused(false)` des Hauptfensters), wird das laufende Senden ebenfalls mit `pause()` beendet. Ob iOS dieses Ereignis zuverlässig schickt, prüft Task 9 am Gerät.
- Ordner: `app.path().app_data_dir()/transfer` auf allen Plattformen, also nicht `document_dir`. Nach dem ersten Schreiben ruft Sky auf iOS `exclude_from_backup` für den Ordner auf. Im Rauchtest ist der Ordner `temp_dir()/vario-smoke-test-transfer`.
- Kartenadresse für den Rückgriff: `share::load_source(&app)`.

- [ ] **Step 1: Unit-Tests in `send.rs` schreiben:** `gate_refuses_while_running`, `gate_refuses_a_second_send`, `start_pauses_without_waiting` (ein Senden hält `SendControl`, `pause_for_start` kehrt in unter 50 ms zurück, und das Control meldet `Paused`), `pair_codes_and_map_codes_are_told_apart` (eine Funktion `code_kind(text) -> CodeKind { Pair, Map }`), `the_transfer_folder_is_not_the_documents_folder` (Pfadfunktion mit festen Eingaben), `hidden_and_unknown_names_are_refused` (`send_flights` nimmt nur Namen an, die `flights::list` zeigt; `.session-…` und `../x.igc` werden abgelehnt).
- [ ] **Step 2: `cargo test -p vario-app send` ausführen.** Erwartet: FAIL.
- [ ] **Step 3: Umsetzen.**
- [ ] **Step 4: Tests ausführen** mit `cargo test -p vario-app` und `cargo clippy -p vario-app --all-targets -- -D warnings`. Erwartet: PASS.
- [ ] **Step 5: Commit** `Add pairing and sending commands to Sky, locked while flying`

---

### Task 8: Sky: Oberfläche, Rauchtest und Doku

**Files:**
- Modify: `apps/sky/ui/index.html`, `apps/sky/ui/app.js`, `apps/sky/ui/style.css`, `apps/sky/src-tauri/src/smoke.rs`, `apps/sky/src-tauri/Info.ios.plist`, `apps/sky/CLAUDE.md`, `README.md`

**Interfaces:**
- Consumes: Task 7.
- **Einstellungen**, bei der Adresse von Base: „Mit Base koppeln“ (Scanner). Danach steht dort „Gekoppelt mit Base (<Adresse>)“ mit „Kopplung aufheben“ (nach Rückfrage, gesperrt während des Sendens).
- **Seite „Flüge“:** oben „Neue an Base senden (n)“ mit n = Zahl der `in_batch`. Ist n = 0, ist der Knopf gesperrt. Ohne Kopplung heißt er „Mit Base koppeln“ und führt zu den Einstellungen. Bei jedem Flug steht „An Base senden“ und der Status: „nicht gesendet“, „gesendet“, „In Base bestätigen“ oder „In Base gelöscht“. Nicht sendbare Flüge zeigen „kann nicht gesendet werden“ ohne Knopf. Während des Sendens gibt es einen Fortschritt (Phase, Bytes) und „Abbrechen“. Am Ende steht eine Zusammenfassung: „3 gesendet, 1 Fehler“ und gegebenenfalls der Grund für das Aufhören.
- Läuft das Vario, sind die Knöpfe gesperrt mit dem Hinweis „Senden geht nur, wenn Sky gestoppt ist.“
- Beim Öffnen der Seite ruft Sky `refresh_flight_transfers` auf.
- Fehlertexte nach Code, wie in Trail: `transfer_unreachable` → „Base ist nicht erreichbar. Läuft Base, und ist das Teilen an?“, `transfer_not_paired` → „Base kennt dieses Gerät nicht mehr. Bitte neu koppeln.“, `transfer_wrong_base` → „An der Adresse antwortet eine andere Base.“, `transfer_base_full` → „Auf Base ist nicht genug Platz.“, `transfer_base_outdated` → „Bitte Base aktualisieren.“, `transfer_pair_expired` → „Der Code ist abgelaufen. Bitte in Base einen neuen zeigen.“, `transfer_pair_used` → „Der Code wurde schon benutzt.“, sonst „Senden fehlgeschlagen ({code}).“
- `Info.ios.plist`, `NSLocalNetworkUsageDescription`: „Lädt Kartenregionen von ZeroGrid Base am Computer im Heimnetz und sendet Flüge dorthin.“
- Rauchtest: Mit `VARIO_SMOKE_PAIR=<code>` (Code aus `share-serve --pair`) koppelt der Rauchtest nach dem Flug über den echten Knopf. Danach sendet er über „Neue an Base senden“ und gibt `sent: <n>` und den Status des Flugs aus. Ohne die Variable passiert nichts davon.

- [ ] **Step 1: Rauchtest erweitern**, wie oben.
- [ ] **Step 2: Rauchtest mit `share-serve --pair` in einem eigenen `HOME` ausführen** (`HOME=$(mktemp -d) VARIO_SMOKE_TEST=1 VARIO_SMOKE_PAIR=… cargo run -p vario-app`). Erwartet: FAIL, denn der Knopf fehlt.
- [ ] **Step 3: Oberfläche umsetzen.**
- [ ] **Step 4: Rauchtest noch einmal ausführen.** Erwartet: `sent: 1`, Status `sent` und kein Skriptfehler. Ohne `VARIO_SMOKE_PAIR` läuft der bisherige Rauchtest unverändert.
- [ ] **Step 5: Doku.** `apps/sky/CLAUDE.md` beschreibt Koppeln, Senden, Speicherort, Sperre und Rauchtest. Das README beschreibt Senden aus Sky und `tour-send --sky`.
- [ ] **Step 6: Alle Prüfungen** aus den Global Constraints und die Selbsttests von Base. **Danach anhalten und dem Nutzer zeigen.**
- [ ] **Step 7: Commit** `Pair and send flights from Sky's flight page`

---

### Task 9: Übergabe für den Mac

**Files:**
- Create: `docs/superpowers/plans/2026-12-02-uebergabe-fluege-sky-mac.md`
- Modify: `apps/sky/plugins/vario-sensors/ios/Sources/VarioSensorsPlugin.swift`

**Interfaces:**
- Consumes: Task 7 (Plugin-Befehle `deviceName`, `excludeFromBackup`).
- Swift: `deviceName` gibt `UIDevice.current.name` zurück. `excludeFromBackup` setzt `URLResourceValues.isExcludedFromBackup = true` für den Pfad.

- [ ] **Step 1: Swift-Befehle schreiben.** Hier kann man sie nicht bauen; das passiert im ersten Schritt der Übergabe.
- [ ] **Step 2: Übergabe schreiben**, im Aufbau wie `2026-11-30-uebergabe-touren-trail-mac.md`:
  1. Branch holen, iOS-Build von Sky. Swift-Fehler beheben.
  2. Auf dem iPhone: In Base „Gerät koppeln“, in Sky „Mit Base koppeln“. In der Geräteliste von Base steht „<iPhone> (Sky)“.
  3. Den Flug vom 29.11. einzeln senden. Base meldet ihn, und es entsteht kein zweiter Flug, falls er schon importiert ist.
  4. „Neue an Base senden“, Abbrechen mitten im Senden, „Start“ während des Sendens, App in den Hintergrund und wieder zurück.
  5. Einen in Base gelöschten Flug einzeln senden. Sky zeigt „In Base bestätigen“, nach „Neu anlegen“ in Base „gesendet“.
  6. Prüfen, dass der Ordner `transfer` nicht in der Dateien-App erscheint und vom Backup ausgenommen ist.
  7. Zur Kontrolle eine Tour aus Trail senden: einmal mit der installierten App, einmal mit einem neuen Build.
  8. Gefundene Fehler als Liste zurück nach Linux.
- [ ] **Step 3: Commit** `Hand over building and testing Sky's sending on the Mac`

Das Vorhaben ist erst fertig, wenn der Test vom echten iPhone zur echten Base gelaufen ist.
