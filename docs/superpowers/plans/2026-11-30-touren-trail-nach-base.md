# Touren von Trail an Base senden Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Trail koppelt sich per QR-Code mit Base und sendet Touren einzeln oder gesammelt übers Heimnetz. Base importiert sie und stellt nötige Rückfragen selbst.

**Architecture:** `core-app::transfer` enthält das signierte Protokoll und die Sendeseite, `core-app::receive` Kopplung, Uploads und den Import in einem eigenen Thread. `core-share` nimmt die Anfragen an und gibt sie an `Receiver` weiter. Base (Tauri) und Trail (über `core-ffi`) bekommen nur Bedienung und Anzeige.

**Tech Stack:** Rust, HMAC-SHA-256, `ureq`, SQLite, Tauri/TypeScript, UniFFI, SwiftUI.

**Spec:** `docs/superpowers/specs/2026-11-30-touren-trail-nach-base-design.md`

## Global Constraints

- Branch `feature/tour-transfer` (von `main`, 0cfdb6e). Push nur nach einem Meilenstein und nach Rückfrage. **Anhalten und zeigen:** nach Task 8 (Meilenstein 1) und nach Task 11 (Meilenstein 2).
- Neue Abhängigkeiten in `core-app`: `hmac = "0.13"`, `getrandom = "0.4"`, dazu die vorhandenen `sha2` und `ureq`. **Entscheidung von Claude:** `rustix = { version = "1.1", features = ["fs"] }` nur in `core-share`, für den freien Platz (`statvfs`). Es ist schon in `Cargo.lock`; die Standardbibliothek kann das nicht, `unsafe` ist verboten. `core-app` bekommt die Abfrage als Funktion übergeben.
- `core-app`, `core-storage` und `core-ffi` müssen für iOS und Android kompilieren. Clippy verbietet `unwrap`/`expect` außerhalb von Tests.
- Werte: Schlüssel 32 Byte, Kopplungscode 10 min, Sitzung 30 min ohne Anfrage, Stück höchstens 4 MiB (`4 << 20`), Reserve 1 GiB (`1 << 30`), unfertiger Upload 7 Tage nach dem letzten Stück. Höchstens 1 unfertiger Upload je Gerät und höchstens 2 der 4 Threads gleichzeitig für Anfragen mit Inhalt.
- **Grenzen von Claude:** `hello` ≤ 4 KiB, andere JSON-Anfragen ≤ 1 MiB; Gesamtfrist je Anfrage 120 s (Kopf weiter 15 s); höchstens 2 bestätigte Sitzungen je Gerät und 8 unbestätigte insgesamt (je 60 s). Neue unbestätigte verdrängen nie bestätigte. Gerätename: ohne Steuerzeichen, höchstens 64 Zeichen, leer → „iPhone“.
- Schlüssel stehen nie in Protokollen, Fehlern oder `Debug`-Ausgaben. Ausgegeben werden sie nur im QR-Code, bei `OUTDOOR_PAIR_CODE_COPY=1` über „Code kopieren“ und vom Testserver `share-serve --pair`.
- Die Sperre der App (`Shared::inner`) wird nie gehalten, während übers Netz übertragen, gehasht, ein Paket gebaut oder entpackt wird.
- Zeitabhängige Regeln bekommen `now_ms: i64` als Parameter. Tests warten nie auf echte Minuten.
- Migration 7 ergänzt nur. `synced_rev`, Tourpaket Version 1 und das Verhalten von `App::import_tour` bleiben gleich. Einzige Ausnahme: Ein Eintrag, der beim Entpacken größer ist als angegeben, wird abgelehnt.
- Texte deutsch, in Base in `i18n/de.ts`; Code, Kommentare und Commits englisch. Keine echten Adressen, Schlüssel oder Touren in Tests und Doku.
- Tests nutzen eigene Ordner, nie `~/.local/share/de.zeibig.zerogrid.base`, `~/zerogrid-test` oder `data/`.
- Jede Task beginnt mit den genannten Tests. Vor jedem Commit laufen `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings` und die Tests der geänderten Crates. Jeder Commit endet mit `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.

## Review Focus

1. Track-Änderung mit „Nein“ beantwortet, später kommt ein Foto dazu: Base übernimmt das Foto und fragt **nicht noch einmal** nach derselben Änderung. → Task 4, `declined_change_is_not_asked_again`.
2. „Ja“ auf eine Rückfrage, aber der Import scheitert (z. B. Platte voll): Frage und Paket bleiben, ein zweiter Versuch geht. → Task 4, `failed_answer_keeps_question`.
3. Base stürzt beim Entpacken ab: Nach dem Neustart gibt es genau eine Tour und keine alten `media/*.part`. → Task 4, `restart_imports_once_and_cleans_parts`.
4. Die Tour wird in Trail gelöscht, während ein Upload unterbrochen ist oder Base noch fragt: Paket und Sendestatus verschwinden, spätere Sammelläufe laufen fehlerfrei. → Task 5, `deleted_tour_leaves_no_package`.
5. Beim Empfang schreibt man in Base gerade eine Notiz zur **selben** Tour: Text, Cursor und Auswahl bleiben, neue Fotos erscheinen. → Task 7, Selbsttest `note_untouched`.

## Dateien

| Datei | Aufgabe |
|---|---|
| `crates/core-storage/src/transfer.rs` (neu), `migrations.rs` | Tabellen und Zugriffe für beide Seiten |
| `crates/core-app/src/transfer/wire.rs` (neu) | Nachrichten, QR-Code, Signaturen |
| `crates/core-app/src/transfer/marks.rs` (neu) | Merkmale einer Tour, „Neues für Base“ |
| `crates/core-app/src/transfer/client.rs`, `outbox.rs` (neu) | Verbindung; Pakete, Sendestatus, Sendevorgang |
| `crates/core-app/src/receive/{mod,auth,uploads,import}.rs` (neu) | Zugang zu Base; Kopplung und Sitzungen; Uploads; Import und Rückfragen |
| `crates/core-share/src/{server,transfer}.rs` | HTTP: Anfragen mit Inhalt, Weitergabe an `Receiver` |
| `crates/core-share/src/bin/tour-send.rs` (neu), `share-serve.rs` | Testprogramm als „iPhone“, Testserver mit Kopplung |
| `apps/base/src-tauri/src/transfer.rs` (neu), `share.rs`, `events.rs` | Kommandos, Start mit Base, Ereignisse |
| `apps/base/ui/src/{pairing,incoming}.ts` (neu), `share.ts`, `tours.ts`, `main.ts` | Kopplung und Geräte; Rückfragen und Meldung |
| `crates/core-ffi/src/transfer.rs` (neu) | Schnittstelle für Swift |
| `apps/trail/ZeroGridTrail/Transfer/*.swift` (neu) | Kopplung, Senden, Status in Trail |

## Protokoll (für Task 2 bis 6 verbindlich)

- **QR-Code:** `zerogrid://pair?v=1&a=http://<ip>:<port>/&b=<base-uuid>&d=<geräte-uuid>&k=<64 hex>`. Beim Lesen: `v` = 1, `a` beginnt mit `http://` oder `https://` und enthält einen Host, jedes Feld genau einmal.
- **MAC:** `mac(key, label, parts)` = HMAC-SHA-256 über `label` und danach jeden Teil, jeweils mit vorangestellter Länge als `u32` (big endian). UUIDs als 16 Byte, Zahlen big endian (`u64`, Status `u16`), Hashes und Zufallswerte als 32 rohe Byte. In JSON und Kopfzeilen stehen sie als kleingeschriebenes Hex.
- **`POST /transfer/v1/hello`** (unsigniert): `Hello { version, device_id, installation_id, client_nonce }` → `HelloReply { base_id, session_id, server_nonce, proof }`. Mit `parts = [base_id, device_id, installation_id, session_id, client_nonce, server_nonce]` gilt `proof = mac(key, "zg1 base", parts)` und Sitzungsschlüssel = `mac(key, "zg1 session", parts)`. Trail prüft `base_id` und `proof`, **bevor** es etwas anderes sendet.
- **Signierte Anfrage:** Kopfzeilen `X-ZG-Session`, `X-ZG-Counter` (ab 1, streng steigend), `X-ZG-Digest` (SHA-256 des Inhalts) und `X-ZG-Mac = mac(session, "zg1 request", [method, target, counter, content_length, digest])`. `target` enthält die Query. Die erste gültige Anfrage bestätigt die Sitzung. Signatur und Zähler werden **vor** dem Lesen des Inhalts geprüft, der Zähler wird dabei unteilbar weitergesetzt.
- **Signierte Antwort:** `X-ZG-Mac = mac(session, "zg1 response", [counter, status, sha256(body)])`. Der Inhalt ist immer JSON, Fehler sind `{"code": "…"}`. Fehlt die Signatur oder ist sie falsch, gilt die Antwort nie als Erfolg.
- **Unsignierte Ablehnungen:** 401 (Sitzung, Gerät oder Signatur ungültig), 403 mit `pair_used` oder `pair_expired`, 409 (alter Zähler), 411 (Länge fehlt, auch bei `Transfer-Encoding`), 413 (zu groß), 426 mit `transfer_version`, 503 (beide Plätze belegt). Nach 401 baut Trail genau einmal eine neue Sitzung auf. Antwortet `hello` mit 401, 403 ohne Code, 404 oder 405, heißt das „nicht gekoppelt“.
- **Endpunkte** (signiert, unter `/transfer/v1/`):

| Anfrage | Inhalt → Antwort |
|---|---|
| `POST pair` | `PairRequest { name }` → `{}`; offene Kopplungen dürfen nur das |
| `POST compare` | `TourMarks` → `CompareReply { state }` |
| `POST uploads` | `BeginUpload { kind: "tour", item_id, size, sha256 }` → `UploadReply { id, state }` |
| `PUT uploads/<id>?offset=<n>` | Stück → `UploadReply`; falsche Position: Status 409 mit `UploadReply` |
| `POST uploads/<id>/finish` | leer → `UploadReply`; darf wiederholt werden |
| `GET uploads/<id>`, `GET tours/<tour-id>` | → `UploadReply` (bei `tours` das letzte Ergebnis **dieses** Geräts) |
| `DELETE uploads/<id>` | nur im Stand `receiving`, sonst signierter Fehler 409 `not_cancellable` |

- Signierte Fehlercodes: `base_full`, `bad_request`, `not_found`, `not_cancellable`, `pair_used`, `pair_expired`, `internal`. Uploads eines anderen Geräts sind immer `not_found`.

---

## Meilenstein 1: Kern und Base (Linux)

### Task 1: Speicher und Merkmale einer Tour

**Files:**
- Create: `crates/core-storage/src/transfer.rs`, `crates/core-app/src/transfer/{mod,marks}.rs`
- Modify: `crates/core-storage/src/{migrations,lib}.rs`, `crates/core-app/src/{lib,tour_import}.rs`
- Test: `crates/core-storage/tests/transfer.rs`, `crates/core-app/tests/transfer_marks.rs`

**Interfaces:**
- Produces (Migration 7, alle Tabellen `STRICT`, Zeiten in ms):
  - `transfer_devices(id BLOB PK, installation_id BLOB, name TEXT, key BLOB, paired_at INTEGER, last_sent_at INTEGER NULL)`
  - `transfer_uploads(id BLOB PK, device_id BLOB, device_name TEXT, kind TEXT, item_id BLOB, size INTEGER, sha256 BLOB, received INTEGER, state_json TEXT, answer TEXT NULL, created_at INTEGER, updated_at INTEGER)`, ohne Fremdschlüssel, damit Fragen ein entferntes Gerät überdauern
  - `transfer_declined(tour_id BLOB PK, marks_json TEXT)`
  - `transfer_base(one INTEGER PK CHECK (one = 1), base_id BLOB, device_id BLOB, key BLOB, address TEXT, paired_at INTEGER)`
  - `transfer_sent(base_id BLOB, tour_id BLOB, status TEXT, missing INTEGER, done_json TEXT NULL, pending_json TEXT NULL, upload_json TEXT NULL, updated_at INTEGER, PRIMARY KEY (base_id, tour_id))`
- Produces (`core-storage`): je Tabelle eine Struktur (`DeviceRow`, `UploadRow`, `PairedBaseRow`, `SentRow`) und `Storage`-Methoden zum Lesen, Schreiben und Löschen. `DeviceRow` und `PairedBaseRow` zeigen in `Debug` statt des Schlüssels `[redacted]`. Dazu `Storage::track_marks(&self, id: Uuid) -> Result<(Option<Activity>, Vec<(Uuid, Activity, SegmentReason, u64)>), StorageError>`, das Punkte per SQL zählt, ohne sie zu laden (Sportart wie `Track::segment_activity`), und `Storage::delete_transfer_sent_for(&mut self, tour_id: Uuid) -> Result<(), StorageError>`.
- Produces (`core-app`, alle `Serialize, Deserialize, Debug, Clone, PartialEq`):
  - `pub struct SectionMark { pub id: Uuid, pub activity: Activity, pub reason: SegmentReason, pub points: u64 }`
  - `pub struct TourMarks { pub tour_id: Uuid, pub activity: Option<Activity>, pub sections: Vec<SectionMark>, pub media: Vec<Uuid> }`
  - `TourMarks::same_track(&self, other: &TourMarks) -> bool` und `TourMarks::has_news(&self, done: &TourMarks) -> bool` (anderer Track oder eine Medien-ID, die in `done` fehlt)
  - `App::tour_marks(&self, id: Uuid) -> Result<TourMarks, AppError>` und `pub(crate) fn package_marks(zip: &Path) -> Result<TourMarks, AppError>`
- `differs` vergleicht künftig über `same_track`, damit Import und Abgleich dieselbe Regel nutzen.

- [ ] **Step 1: Tests schreiben.** `core-storage`: `migration_7_keeps_existing_data` (Datenbank mit Stand 6, Tour, Medium und Einstellung; danach unverändert, Version 7), `transfer_rows_roundtrip`, `secrets_are_redacted` (`!format!("{row:?}").contains("171")` für den Schlüssel `[0xab; 32]`, denn 171 = 0xab; dazu kein `"abab"`). `core-app`:

```rust
#[test] fn marks_survive_package_and_import() {
    // Tour mit zwei Sportarten, Rast, Foto und Notiz: exportieren, in zweite App importieren.
    assert_eq!(base.tour_marks(id).unwrap(), phone.tour_marks(id).unwrap());
}
#[test] fn news_is_only_what_import_takes() {
    // Name, Notiztext, gelöschtes Medium: false. Neues Foto, andere Sportart eines Abschnitts,
    // andere Punktzahl: true. Gleiche Medien in anderer Reihenfolge: false.
}
```

  Der Vergleich im ersten Test sortiert `media` auf beiden Seiten. Weicht nur `activity` ab, richtet sich `tour_marks` nach dem Wert, den der Import speichert, und der Test hält das fest.
- [ ] **Step 2:** `cargo test -p core-storage --test transfer && cargo test -p core-app --test transfer_marks` → schlägt fehl (Tabellen und Typen fehlen).
- [ ] **Step 3: Implementieren.** `package_marks` nutzt `open_package`.
- [ ] **Step 4:** Beide Befehle und `cargo test -p core-app --test tour_import` → PASS.
- [ ] **Step 5: Commit** `Add storage and marks for sending tours`.

### Task 2: Protokoll, Kopplung und Sitzungen

**Files:**
- Create: `crates/core-app/src/transfer/wire.rs`, `crates/core-app/src/receive/{mod,auth}.rs`
- Modify: `Cargo.toml`, `crates/core-app/Cargo.toml`, `crates/core-app/src/{app,error,lib}.rs`
- Test: in `wire.rs`, `crates/core-app/tests/receive_auth.rs`

**Interfaces:**
- Produces (`wire`):
  - `pub struct Secret([u8; 32])` mit `Secret::random() -> Result<Secret, AppError>`; `Debug` gibt `[redacted]` aus
  - `pub struct PairCode { pub address: String, pub base_id: Uuid, pub device_id: Uuid, pub key: Secret }` mit `to_url(&self) -> String` und `parse(&str) -> Result<PairCode, AppError>`
  - `pub fn mac(key: &Secret, label: &str, parts: &[&[u8]]) -> [u8; 32]` und `pub fn verify(key: &Secret, label: &str, parts: &[&[u8]], tag: &[u8]) -> bool` (mit `Mac::verify_slice`)
  - die Nachrichten des Protokolls mit genau diesen Feldern, dazu `pub enum CompareState { New, Complete, Updates, Deleted }`
  - `#[serde(tag = "kind", rename_all = "snake_case")] pub enum UploadState { Receiving { offset: u64 }, Importing, Done { missing: u32 }, Waiting { missing: u32 }, DeletedInBase, Superseded, Failed { code: String } }`
- Produces (`receive`):
  - `pub struct ReceiverOptions { pub free_space: Arc<dyn Fn(&Path) -> io::Result<u64> + Send + Sync> }`
  - `App::receiver(&self, options: ReceiverOptions) -> Result<Arc<Receiver>, AppError>`; hält nur `Arc<Shared>`, **kein** zweites `App` (dessen `Drop` stoppt die Ortung). Erzeugt beim ersten Mal die Base-Kennung (Einstellung `transfer.base_id`).
  - `Receiver::start_pairing(&self, address: &str, now_ms: i64) -> Result<Pairing, AppError>` mit `pub struct Pairing { pub code: PairCode, pub expires_at_ms: i64 }`. Ein neuer Code macht einen noch unbenutzten ungültig.
  - `Receiver::close_pairing(&self)`, `Receiver::devices(&self) -> Result<Vec<DeviceInfo>, AppError>`, `Receiver::remove_device(&self, id: Uuid) -> Result<(), AppError>`, `Receiver::end_sessions(&self)`, `Receiver::active(&self, now_ms: i64) -> bool` (gekoppeltes Gerät oder offene Kopplung)
  - `pub struct DeviceInfo { pub id: Uuid, pub name: String, pub paired_at_ms: i64, pub last_sent_at_ms: Option<i64> }`
  - `pub struct SignedHead { pub method: String, pub target: String, pub session: String, pub counter: String, pub digest: String, pub mac: String, pub content_length: u64 }`
  - `pub struct Reply { pub status: u16, pub body: Vec<u8>, pub mac: Option<String> }`
  - `Receiver::hello(&self, body: &[u8], now_ms: i64) -> Reply`, `Receiver::authorize(&self, head: &SignedHead, now_ms: i64) -> Result<Authorized, Reply>`, `Receiver::answer(&self, request: Authorized, body: &[u8], now_ms: i64) -> Reply`. `Authorized` enthält private Felder; `authorize` lehnt auch zu große Inhalte je nach Ziel mit 413 ab. `answer` prüft zuerst die Prüfsumme des Inhalts und bei einem entfernten Gerät noch einmal den Zugang.
  - `AppListener::on_transfer(&self, _event: &TransferEvent) {}` mit `#[serde(tag = "kind", rename_all = "snake_case")] pub enum TransferEvent { Devices, Questions, Received { track_id: Uuid, name: Option<String>, device: String, added: usize, missing: u32, is_new: bool }, Failed { device: String, code: String } }`
- `AppError::Transfer(TransferError)`. `TransferError::code()` liefert `transfer_unreachable`, `transfer_interrupted`, `transfer_not_paired`, `transfer_wrong_base`, `transfer_version`, `transfer_base_full`, `transfer_rejected`, `transfer_busy`, `transfer_pair_code`, `transfer_pair_expired`, `transfer_pair_used` oder `transfer_internal`.

- [ ] **Step 1: Tests schreiben.**
  - `wire`: `mac_frames_parts` (`mac(k, "x", &[b"ab", b"c"]) != mac(k, "x", &[b"a", b"bc"])`) und `mac_known_vector` (Erwartung einmal mit Pythons `hmac` für `key=[7;32]`, Label `zg1 test`, Teile `b"a"` und `b"bc"` berechnet). Dazu `pair_code_roundtrip`, `pair_code_rejects_foreign_codes` (Karten-URL, `v=2`, Schlüssel mit 63 Zeichen, doppeltes Feld, `a=file:///x`) und `secret_debug_is_redacted`.
  - `receive_auth`, mit einem kleinen Client im Test, der nur `wire` nutzt: `pairing_works_once`, `pairing_expires_after_ten_minutes` (bei 600 000 ms `pair_expired`, bei 599 999 ms gekoppelt), `closing_dialog_voids_unused_code`, `lost_pair_answer_can_be_repeated` (dieselbe Installation auch nach `close_pairing`, eine andere bekommt `pair_used`), `base_proves_itself_first` (jede Änderung an `proof`, `base_id` oder einem Zufallswert fällt auf), `changed_or_replayed_request_is_refused` (Methode, Ziel, Zähler, Länge, Prüfsumme, Inhalt, MAC; gleicher Zähler zweimal, auch aus zwei Threads: genau eine Anfrage gelingt), `response_is_bound_to_request`, `pending_device_can_only_pair`, `removed_device_is_out_at_once` (auch zwischen `authorize` und `answer`), `sessions_end_after_thirty_minutes`, `hello_flood_keeps_confirmed_sessions` (1000 `hello`, die bestätigte Sitzung geht weiter), `device_name_is_cleaned` und `dropping_receiver_keeps_location_source` (Ortung liefert danach weiter Positionen).
- [ ] **Step 2:** `cargo test -p core-app wire && cargo test -p core-app --test receive_auth` → schlägt fehl.
- [ ] **Step 3: Implementieren.** Offene Kopplungen und Sitzungen stehen nur im Speicher, Geräte in der Datenbank. Nach der ersten Anmeldung merkt sich Base Kopplung und Installation bis zum Ablauf der 10 Minuten. `answer` kennt hier nur `pair`, alles andere ergibt `not_found`.
- [ ] **Step 4:** Beide Befehle → PASS.
- [ ] **Step 5: Commit** `Add pairing and signed sessions for tour transfer`.

### Task 3: Uploads annehmen, über HTTP

**Files:**
- Create: `crates/core-app/src/receive/uploads.rs`, `crates/core-share/src/transfer.rs`
- Modify: `crates/core-app/src/receive/mod.rs`, `crates/core-share/{Cargo.toml,src/server.rs,src/lib.rs}`
- Test: `crates/core-app/tests/receive_uploads.rs`, `crates/core-share/tests/transfer.rs`

**Interfaces:**
- Consumes: `Receiver`, `SignedHead`, `Authorized`, `Reply`, `UploadState` (Task 2), `TourMarks` (Task 1).
- Produces:
  - `answer` beantwortet alle Endpunkte. Dateien liegen unter `<data_dir>/incoming/<upload-id>.part`, nach `finish` unter `<upload-id>.zip`. `finish` setzt `Importing`, den Import übernimmt Task 4.
  - `Receiver::clean_up(&self, now_ms: i64) -> Result<(), AppError>`: löscht Uploads, die 7 Tage kein Stück bekommen haben, und Dateien ohne Eintrag. Läuft beim Öffnen und bei jeder Anmeldung eines Uploads.
  - `core-share`: `ShareServer::start_with_transfer(addr: SocketAddr, content: Arc<dyn ShareContent>, receiver: Arc<Receiver>, options: ShareOptions) -> io::Result<ShareServer>` und `pub fn free_space(path: &Path) -> io::Result<u64>`. `ShareServer::start` bleibt unverändert und nur lesbar.
- Abgleich: Merkmale in `transfer_declined` gelten als derselbe Track. `Complete` heißt: Track gleich oder abgelehnt, und jede Medien-ID ist laut `media_known` bekannt.

- [ ] **Step 1: Tests schreiben.**
  - `receive_uploads`: `pieces_resume_at_confirmed_offset` (Abbruch nach jedem Stück von 9 MiB und neuer `Receiver`; danach sind die Bytes gleich), `repeated_piece_is_confirmed_not_written`, `wrong_offset_names_the_right_one`, `same_begin_gives_same_upload`, `other_package_replaces_partial`, `uploads_of_other_devices_are_not_found`, `oversized_piece_and_total_are_refused`, `full_disk_is_refused_before_upload` (Paket 100: freie `200 + (1 << 30) - 1` Bytes → `base_full`, eines mehr → angenommen; beim Fortsetzen zählt statt der ersten Paketgröße nur der Rest), `write_error_keeps_offset`, `partials_expire_after_seven_days`, `delete_only_while_receiving`, `removing_device_deletes_only_partials`, `compare_changes_nothing` (alle vier Stände, dazu in Base gelöschtes Medium und abgelehnter Track; Inhalt der Datenbank vorher und nachher gleich).
  - `core-share/tests/transfer.rs`, über echte TCP-Verbindungen: `read_only_without_device` (`POST /transfer/v1/hello` → 405), `unsigned_body_is_never_read` (Kopf mit 4 MiB, falscher MAC und kein Inhalt → 401 innerhalb von 1 s), `length_is_required` (411, auch bei `Transfer-Encoding: chunked`; 413 bei 4 MiB + 1), `maps_stay_available` (zwei langsame Uploads: der dritte bekommt 503, `catalog.json` antwortet innerhalb von 1 s), `slow_body_hits_total_deadline` (im Test 400 ms), `stop_cuts_running_upload` (`stop()` kehrt innerhalb von 1 s zurück und beendet die Sitzungen; danach geht es mit neuer Sitzung an der bestätigten Position weiter).
- [ ] **Step 2:** `cargo test -p core-app --test receive_uploads && cargo test -p core-share` → die neuen Tests schlagen fehl.
- [ ] **Step 3: Implementieren.** Ein Stück gilt erst nach `write_all`, `sync_data` und Datenbankeintrag als bestätigt. Ist die Datei nach einem Absturz länger als `received`, wird sie gekürzt; ist sie kürzer, gilt ihre Länge. Je Upload gibt es eine eigene Sperre. Hat eine Anfrage einen Inhalt, belegt sie ihren Platz vor dem Lesen und gibt ihn mit einem Guard auch bei Panik wieder frei. `Expect: 100-continue` wird erst nach der Prüfung der Signatur beantwortet.
- [ ] **Step 4:** Beide Befehle → PASS, auch alle vorhandenen Tests in `server.rs`.
- [ ] **Step 5: Commit** `Receive tour uploads in the home network share`.

### Task 4: Import, Rückfragen und Neustart

**Files:**
- Create: `crates/core-app/src/receive/import.rs`
- Modify: `crates/core-app/src/{tour_import,lib}.rs`, `crates/core-app/src/receive/{mod,uploads}.rs`
- Test: `crates/core-app/tests/receive_import.rs`

**Interfaces:**
- Consumes: fertige Uploads (Task 3), `package_marks` (Task 1).
- Produces:
  - `pub(crate) fn import_tour_in(shared: &Shared, zip: &Path, mode: ImportMode) -> Result<TourImport, AppError>`; `App::import_tour` ruft nur noch diese Funktion auf.
  - `pub enum QuestionKind { Changed, Deleted }` und `pub struct Question { pub upload_id: Uuid, pub tour_id: Uuid, pub name: Option<String>, pub device: String, pub kind: QuestionKind }` (serde `snake_case`)
  - `Receiver::questions(&self) -> Result<Vec<Question>, AppError>` (älteste zuerst), `Receiver::answer_question(&self, upload_id: Uuid, yes: bool) -> Result<(), AppError>`, `Receiver::wait_idle(&self, timeout: Duration) -> bool` (für Tests und Programme)
- Ablauf im Import-Thread, immer nur ein Upload zur Zeit:
  1. Größe, SHA-256 und Tour-ID prüfen (`Failed { code: "transfer_rejected" }`). Entpackte Gesamtgröße plus 1 GiB muss frei sein (`Failed { code: "transfer_base_full" }`).
  2. Erst jetzt eine ältere wartende Sendung derselben Tour auf `Superseded` setzen, auch von einem anderen Gerät, und ihr Paket löschen.
  3. Mit `ImportMode::Default` importieren. Danach ist `missing` die Zahl verschiedener Medien-IDs in `tour.json`, die `media_known` nicht kennt.
  4. `Deleted` → `Waiting` mit Frage `Deleted`. Geänderter und noch nicht abgelehnter Track → `Waiting` mit Frage `Changed`. Sonst `Done`.
- Antworten: „Ja“ speichert `answer` vor dem Import (`recreate` oder `replace_track`) und löscht nach dem Erfolg den Eintrag in `transfer_declined`. „Nein“ führt bei `Changed` zu `Done` und merkt sich die Merkmale in `transfer_declined`, bei `Deleted` zu `DeletedInBase`.
- Ereignisse: `Received` nur, wenn eine Tour neu angelegt (`is_new: true`), ein Track ersetzt oder etwas hinzugefügt wurde; `Questions` bei jeder Änderung der Fragen, `Devices` bei Geräteänderungen und neuem „zuletzt gesendet“, `Failed` bei Fehlern. Ereignisse kommen ohne gehaltene Sperren, nachdem der Stand gespeichert ist.

- [ ] **Step 1: Tests schreiben:** `new_tour_is_imported_once`, `known_tour_adds_media`, `changed_track_waits_and_media_are_there`, `answers_have_their_effect` (beide Fragen, jeweils „Ja“ und „Nein“), `declined_change_is_not_asked_again` (danach ein neues Foto → `Done`, Foto da; eine **andere** Track-Änderung fragt wieder), `failed_answer_keeps_question` (freier Platz erst 0, dann genug: Frage bleibt, zweites „Ja“ gelingt), `newer_package_supersedes_question` (auch von einem zweiten Gerät; ein **kaputtes** neueres lässt die Frage stehen), `question_survives_restart_and_device_removal`, `missing_media_are_counted` (Paket mit einer fehlenden Fotodatei → `Done { missing: 1 }`), `bad_checksum_or_tour_id_is_rejected`, `inflated_size_is_refused` (zu große Angabe → `transfer_base_full`; Eintrag größer als angegeben → Fehler, keine Tour, keine `.part`), `restart_imports_once_and_cleans_parts` (Neustart vor dem Import, nach dem Import ohne gespeichertes Ergebnis und nach gespeichertem „Ja“; dazu eine alte Datei `media/x.part` und eine andere Datei, die bleibt), `two_devices_are_imported_one_by_one`, `recording_goes_on_during_import` und `import_goes_on_after_end_sessions`.
- [ ] **Step 2:** `cargo test -p core-app --test receive_import` → schlägt fehl.
- [ ] **Step 3: Implementieren.** Der Thread hält `Arc<Shared>` und den Zustand des Empfangs, aber keinen `Arc<Receiver>`. Beim Drop des `Receiver` endet er nach dem laufenden Import, ohne dass jemand auf ihn wartet. `App::receiver` löscht `media/*.part`, bevor der Thread startet, und reiht dann alle Uploads in `Importing` sowie gespeicherte Antworten ein. Scheitert eine Antwort, wird `answer` geleert und die Sendung wartet wieder. `extract` liest höchstens `size() + 1` Bytes und lehnt alles ab, was größer ist als angegeben.
- [ ] **Step 4:** `cargo test -p core-app` → PASS, auch alle vorhandenen Import-Tests.
- [ ] **Step 5: Commit** `Import received tours and keep questions for Base`.

### Task 5: Sendeseite im Kern und Testprogramm

**Files:**
- Create: `crates/core-app/src/transfer/{client,outbox}.rs`, `crates/core-share/src/bin/tour-send.rs`
- Modify: `crates/core-app/src/{app,lib}.rs`, `crates/core-app/src/transfer/mod.rs`, `crates/core-share/src/bin/share-serve.rs`
- Test: `crates/core-share/tests/send.rs` (echter Server und zwei `App`, „Telefon“ und „Base“)

**Interfaces:**
- Consumes: Protokoll (Task 2), Server (Task 3), Import (Task 4), `export_tour`.
- Produces (`core-app`):
  - `App::pair_with_base(&self, code: &str, device_name: &str) -> Result<PairedBase, AppError>`, `App::paired_base(&self) -> Result<Option<PairedBase>, AppError>`, `App::unpair_base(&self) -> Result<(), AppError>` mit `pub struct PairedBase { pub base_id: Uuid, pub address: String, pub paired_at_ms: i64 }`
  - `pub enum SendStatus { NotSent, Sent, Incomplete, Updates, Waiting, DeletedInBase }`, `pub struct TourTransfer { pub track_id: Uuid, pub status: SendStatus, pub missing: u32, pub in_batch: bool }`, `App::tour_transfers(&self) -> Result<Vec<TourTransfer>, AppError>` (ohne laufende oder unterbrochene Aufzeichnung; ohne Kopplung leer)
  - `pub struct TourToSend { pub track_id: Uuid, pub utc_offset_min: i32 }`, `pub enum SendPhase { Comparing, Packing, Uploading, Importing }`, `pub struct SendProgress { pub track_id: Uuid, pub index: usize, pub total: usize, pub phase: SendPhase, pub done_bytes: u64, pub total_bytes: u64 }`
  - `pub struct SendControl` mit `new()`, `pause(&self)` (Upload bleibt) und `cancel(&self)` (Upload wird gelöscht); `cancel` gilt auch nach `pause`
  - `App::send_tours(&self, tours: &[TourToSend], batch: bool, control: &SendControl, progress: &mut dyn FnMut(SendProgress)) -> Result<SendSummary, AppError>` mit `pub struct SendSummary { pub tours: Vec<SentTour>, pub stopped: Option<String> }` und `pub struct SentTour { pub track_id: Uuid, pub status: SendStatus, pub missing: u32, pub error: Option<String> }`. `stopped` ist ein Fehlercode, `paused` oder `cancelled`. Läuft schon ein Sendevorgang, kommt `transfer_busy`.
  - `App::refresh_waiting(&self) -> Result<bool, AppError>` (`true`, wenn sich ein Status geändert hat; ohne wartende Touren keine Netzwerkanfrage), `App::outbox_dir(&self) -> PathBuf` (`<data_dir>/outbox`, wird angelegt)
- **Status und Sammelknopf:** Verglichen wird `tour_marks` mit `done_json`, beim Warten mit `pending_json`.

| Gespeichert | Nichts Neues | Neues |
|---|---|---|
| kein abgeschlossener Stand | – | `NotSent`, zählt mit |
| gesendet | `Sent` | `Updates`, zählt mit |
| unvollständig | `Incomplete` | `Updates`, zählt mit |
| wartet | `Waiting` | `Waiting`, zählt mit |
| in Base gelöscht | `DeletedInBase` | `DeletedInBase`, zählt nicht mit |

- **Speichern:** „Wartet“ heißt, `pending_json` ist gesetzt. `status`, `missing` und `done_json` behalten solange den Stand davor (`not_sent`, `sent`, `incomplete` oder `deleted_in_base`).
- **Ergebnisse:** `Done { missing: 0 }` → gesendet, `Done { missing > 0 }` → unvollständig; beides übernimmt die Merkmale **aus dem Paket** (`package_marks`) nach `done_json`. `Waiting` speichert sie in `pending_json`, das Ergebnis von `refresh_waiting` verschiebt sie nach `done_json`. `DeletedInBase` löscht `pending_json` und setzt `deleted_in_base`. `Superseded` und `Failed` löschen nur `pending_json`, damit gilt wieder der Stand davor. `Complete` beim Abgleich setzt ohne Upload die verglichenen Merkmale als gesendet.
- Vor jedem Senden klärt Trail zuerst einen gespeicherten Upload derselben Tour (`GET uploads/<id>`). Geht er weiter oder ist er fertig, entfällt der Abgleich; bei `not_found` wird er verworfen.
- **Paket:** `<outbox>/<tour-id>.zip`. `upload_json` enthält Upload-ID, Größe, SHA-256, Merkmale und einen Stempel: SHA-256 über das GPX und `tour_manifest` mit `exported_at_ms = 0`. Nur bei gleichem Stempel geht es mit demselben Paket weiter, sonst wird der alte Upload nach Möglichkeit gelöscht und neu begonnen. Stempel vor **und** nach dem Bauen bilden; weichen sie ab, einmal neu bauen und danach mit `transfer_interrupted` abbrechen. Das Paket verschwindet erst, wenn der Stand weder `Receiving` noch `Importing` ist.
- **Verbindung:** eigener `ureq`-Agent mit `max_redirects(0)`, 5 s für den Aufbau, 120 s je Anfrage, Antwort ≤ 1 MiB. Bei Verbindungsfehlern und 503 gibt es drei weitere Versuche nach 1, 2 und 4 s, danach `transfer_interrupted`. Hat Base noch nie geantwortet, kommt ohne Wiederholung `transfer_unreachable`. Stücke werden mit fester `Content-Length` aus einem `Read` gesendet, das bei Pause oder Abbruch sofort endet. Auch Wartezeiten enden dann sofort. Das Ergebnis des Imports wird jede Sekunde abgefragt.
- **Adressen:** erst die Sendeadresse, dann Schema, Host und Port der Kartenadresse, wenn diese `http(s)` ist. Nur nach gültigem `proof` wird die zweite zur Sendeadresse. Scheitern beide, gilt: `not_paired` vor `version`, vor `wrong_base`, vor `unreachable`.
- **Sammelsenden:** weiter nach `transfer_rejected` oder wenn eine einzelne Tour nicht gebaut werden kann. Stopp bei `transfer_unreachable`, `transfer_interrupted`, `transfer_not_paired`, `transfer_wrong_base`, `transfer_version`, `transfer_base_full` und `export_no_space`. In Base gelöschte Touren werden nur bei `batch: false` gesendet.
- Während des Imports meldet `cancel` nach `not_cancellable` nicht „abgebrochen“, sondern wartet auf das Ergebnis. `pause` hört sofort auf zu warten.
- Programme: `tour-send --data <ordner> [--pair <code>] [--import <tour.zip>] [--send-all] [--stop-after <bytes>]` mit eigenem Datenordner als „Telefon“. Den Code nimmt es auch aus `ZEROGRID_PAIR_CODE`, damit er nicht in der Prozessliste steht. `--stop-after` pausiert, sobald so viele Bytes bestätigt sind. `share-serve --pair` zeigt einen Kopplungscode; auch ohne diese Option nimmt `share-serve` jetzt Touren gekoppelter Geräte an.

- [ ] **Step 1: Tests schreiben** (kleine Wartezeiten über `#[doc(hidden)] App::set_transfer_retry_delays(&self, Vec<Duration>)`): `pair_send_and_import`, `already_imported_tour_is_not_uploaded` (Base hat die Datei schon importiert; kein `POST uploads`, Status `Sent`), `resume_after_both_restart` (Pause nach 5 MiB von 9 MiB, beide Seiten neu öffnen; es werden weniger als 5 MiB gesendet), `changed_text_rebuilds_package`, `missing_package_starts_over`, `changes_during_upload_stay_news` (Foto kommt nach dem Bauen dazu → `Updates`), `lost_answers_do_not_duplicate` (ein Zwischenserver verwirft je einmal die Antwort auf `pair`, Anmelden, Stück und `finish`), `forged_success_is_never_sent`, `imposter_gets_no_tour_data` (nur `hello` kommt an) und `redirect_is_not_followed`. Dazu `new_address_is_taken_from_map_source`, `status_table` (jede Zeile der Tabelle), `incomplete_then_news`, `waiting_then_answered` (beide Fragen, beide Antworten, `Superseded`), `batch_skips_deleted_single_asks`, `batch_goes_on_or_stops` (jeder Code oben), `cancel_deletes_upload_and_package`, `cancel_during_import_reports_result`, `pause_returns_quickly` (während eines blockierten Stücks in unter 1 s), `second_send_is_busy`, `deleted_tour_leaves_no_package` (unterbrochener Upload und offene Frage), `unpair_and_pair_same_base_keeps_status`, `removed_device_keeps_local_pairing` (`transfer_not_paired`, Kopplung noch da), `recording_goes_on_while_sending` und `refresh_without_waiting_makes_no_request`.
- [ ] **Step 2:** `cargo test -p core-share --test send` → schlägt fehl.
- [ ] **Step 3: Implementieren.** `App::delete_track` löscht auch Sendestatus und Paket; läuft dafür gerade ein Upload, räumt der Sendevorgang beim nächsten Schritt auf. `App::open` löscht Pakete ohne Eintrag. `unpair_base` verlangt, dass nichts gesendet wird, und löscht Kopplung, Pakete und `upload_json`, aber nicht den Sendestatus.
- [ ] **Step 4:** `cargo test -p core-share && cargo test -p core-app` → PASS.
- [ ] **Step 5: Programme zusammen prüfen,** mit zwei Ordnern aus `mktemp -d`: `share-serve --pair` starten. `tour-send` mit dem Code, `--import fixtures/tours/zugspitze-mini.zip --send-all --stop-after 1` endet mit `paused`; noch einmal nur mit `--data … --send-all` endet mit `sent`. (Die Datei ist kleiner als ein Stück. Die Pause kommt deshalb nach dem Upload und vor `finish`, und der zweite Lauf setzt genau dort fort.)
- [ ] **Step 6: Commit** `Send tours from the core and add a test sender`.

### Task 6: Base: Kopplung, Geräte und Start mit Base

**Files:**
- Create: `apps/base/src-tauri/src/transfer.rs`, `apps/base/ui/src/pairing.ts`
- Modify: `apps/base/src-tauri/src/{main,share,events,error,selftest,commands}.rs`, `apps/base/ui/{index.html,src/api.ts,src/share.ts,src/main.ts,src/diagnostics.ts,src/style.css,src/i18n/de.ts}`, `crates/core-app/src/regions.rs`
- Test: `apps/base/src-tauri/src/{share,selftest}.rs` (Modultests), Selbsttest `OUTDOOR_SELFTEST_TRANSFER=<tourpaket.zip>`

**Interfaces:**
- Consumes: `App::receiver`, `Receiver` (Task 2 bis 4), `start_with_transfer`, `free_space` (Task 3), `App::send_tours` (Task 5, nur im Selbsttest).
- Produces:
  - Tauri-Zustand `Arc<Receiver>`; `stop` in `share.rs` ruft nach dem Stoppen `end_sessions` und `close_pairing` auf. Der `Receiver` wird erst nach dem Aufbau des Fensters erzeugt. Scheitert er, meldet Base den Fehler und startet trotzdem; die Freigabe ist dann nur lesbar.
  - `App::share_autostart(&self) -> Result<bool, AppError>` und `App::set_share_autostart(&self, on: bool) -> Result<(), AppError>` (Einstellung `share.autostart`, voreingestellt `false`). Der automatische Start läuft nach dem Fensteraufbau im Hintergrund. Ist der Port belegt, zeigt Base den vorhandenen Fehler `error.share`.
  - Kommandos `transfer_pair_start() -> PairingView { qr_svg, expires_at_ms, code: Option<String> }` (nur bei laufender Freigabe, Adresse wie angezeigt; `code` nur bei `OUTDOOR_PAIR_CODE_COPY=1`), `transfer_pair_close`, `transfer_devices`, `transfer_device_remove(id)`, `share_set_autostart(on)`; `ShareStatus` bekommt `autostart: bool`.
  - Ereignis `transfer:event` mit `TransferEvent`; in `api.ts` `onTransfer(handler)`.
- Texte: Knopf „Gerät koppeln“; Dialog „In Trail „Mit Base koppeln“ antippen und diesen Code scannen. Er gilt für ein Gerät und 10 Minuten.“ und „Touren werden im Heimnetz unverschlüsselt übertragen. Schalte die Freigabe in fremden Netzen aus.“; „Gekoppelt mit „{name}““; „Der Code ist abgelaufen.“ mit „Neuer Code“; Liste „Gekoppelte Geräte“ mit „gekoppelt am {date}“, „zuletzt gesendet {date}“ oder „noch nichts gesendet“; „Entfernen“ mit „„{name}“ entfernen? Das Gerät kann dann nichts mehr senden.“; Schalter „Beim Start von Base einschalten“.

- [ ] **Step 1: Tests schreiben.** Rust: `selftest::check` behandelt `OUTDOOR_SELFTEST_TRANSFER` genau wie `OUTDOOR_SELFTEST_TOURS` (beide Datenordner nötig, echte Ordner abgelehnt); `autostart_is_off_by_default`. Der Selbsttest bedient die Oberfläche und nutzt als „iPhone“ ein zweites `App` in einem Unterordner des Testordners (Kommandos `selftest_phone_pair` und `selftest_phone_send`, nur mit gesetzter Variable). Er meldet `pair_dialog`, `paired_name`, `code_gone_after_close`, `code_gone_after_share_off`, `expired_hint` (Zeitpunkt im Test gesetzt), `device_listed`, `device_removed_cannot_send`, `autostart_saved` und `names_are_text` (Gerätename `<b>x</b>` erscheint wörtlich).
- [ ] **Step 2:** `cargo test -p zerogrid-base` → schlägt fehl. Danach die Kommandos des Selbsttests ergänzen, `(cd apps/base/ui && pnpm build)` und `T=$(mktemp -d); OUTDOOR_DATA_DIR="$T" OUTDOOR_DATA="$T/data" OUTDOOR_SELFTEST_TRANSFER=fixtures/tours/zugspitze-mini.zip cargo run -p zerogrid-base` → `"ok":false`.
- [ ] **Step 3: Implementieren.** Der Dialog ist ein `<dialog id="pair-dialog">`. Schließen (auch mit Escape), Adresswechsel und „Freigabe aus“ machen den Code ungültig. Kommt `Devices` mit einem neuen Gerät, zeigt er statt des Codes den Namen. Gerätenamen werden nur über `textContent` gesetzt.
- [ ] **Step 4:** Beide Befehle aus Step 2 → PASS und `"ok":true`. `OUTDOOR_SELFTEST_SHARE=1` mit eigenem Datenordner bleibt `"ok":true`.
- [ ] **Step 5: Commit** `Let Base pair devices and start sharing on launch`.

### Task 7: Base: Empfang und Rückfragen in „Touren“

**Files:**
- Create: `apps/base/ui/src/incoming.ts`
- Modify: `apps/base/src-tauri/src/{transfer,main}.rs`, `apps/base/ui/{index.html,src/api.ts,src/tours.ts,src/main.ts,src/notes.ts,src/photos.ts,src/diagnostics.ts,src/style.css,src/i18n/de.ts}`
- Test: Selbsttest aus Task 6, erweitert

**Interfaces:**
- Consumes: `onTransfer`, `Receiver::questions`, `Receiver::answer_question`.
- Produces: Kommandos `transfer_questions() -> Vec<Question>` und `transfer_answer(upload_id, yes)`; `showMessage(text, kind, action?: { label: string; run: () => void })`; `ToursPanel.received(trackId: string): Promise<void>`; `<ul id="transfer-questions">` über `#track-list`.
- Texte: „Tour „{name}“ von „{device}“ empfangen“ (neu), „Tour „{name}“ von „{device}“ aktualisiert“ (ergänzt oder ersetzt), bei `missing > 0` zusätzlich „{count} Fotos oder Notizen konnten nicht übernommen werden“ (Einzahl: „1 Foto oder Notiz konnte nicht übernommen werden“); Knopf „Anzeigen“; Tour ohne Namen → Titel wie in der Liste. Fragen „„{name}“ von {device}: Der Track hat sich in Trail geändert. Track aus Trail übernehmen? Fotos und Notizen bleiben.“ und „„{name}“ von {device}: Diese Tour wurde in Base gelöscht. Neu anlegen?“ mit „Ja“ und „Nein“; Fehler „Eine Tour von „{device}“ konnte nicht übernommen werden“.

- [ ] **Step 1: Selbsttest erweitern:** `received_listed` und `selection_kept` (Bereich, Auswahl, Häkchen, Kartenausschnitt und offenes Foto unverändert), `show_opens_tour` („Anzeigen“ auch aus „Karten“), `note_untouched` (ungespeicherter Text, Cursorposition und Fokus in einer Notiz **derselben** Tour bleiben, das neue Foto erscheint; danach wird der Text gespeichert), `questions_shown_without_dialog`, `questions_after_reload`, `answers_work` (beide Fragen, „Ja“ und „Nein“, kein doppelter Klick möglich), `failed_answer_shown_again`, `question_replaced`, `missing_shown` und `two_receives_at_once` (beide Touren in der Liste). Für den echten Neustart startet der Test mit `OUTDOOR_SELFTEST_TRANSFER_PHASE=prepare` und danach im selben Ordner mit `verify` (`questions_after_restart`).
- [ ] **Step 2:** Selbsttest wie in Task 6 → `"ok":false`, weil die neuen Punkte fehlen.
- [ ] **Step 3: Implementieren.** Ereignisse werden nacheinander verarbeitet. `received` lädt die Liste neu und ruft `reload()` nur auf, wenn diese Tour ausgewählt ist. Ist sie nur angehakt, wird sie auf der Karte erneuert. `notes.ts` setzt den Wert des Textfelds nur, wenn er sich wirklich ändert. „Anzeigen“ speichert zuerst eine offene Notiz und wechselt dann den Bereich; schlägt das Speichern fehl, bleibt alles, wie es ist. Beim Start werden Fragen erst nach dem Anmelden von `onTransfer` geladen, damit keine verloren geht.
- [ ] **Step 4:** Selbsttest normal und mit `prepare` + `verify` → jeweils `"ok":true`. Auch `OUTDOOR_SELFTEST_TOURS`, `OUTDOOR_SELFTEST_SHELL` und `OUTDOOR_SELFTEST_CLOSE` (`saved`) bleiben grün, mit den Ordnern laut README.
- [ ] **Step 5: Commit** `Show received tours and their questions in Base`.

### Task 8: FFI, Doku und Übergabe an den Mac

**Files:**
- Create: `crates/core-ffi/src/transfer.rs`, `docs/superpowers/plans/2026-11-30-uebergabe-touren-trail-mac.md`
- Modify: `crates/core-ffi/src/lib.rs`, `README.md`
- Test: `crates/core-ffi/tests/transfer.rs`

**Interfaces:**
- Consumes: alles aus Task 5.
- Produces (`CoreApp`, Fehler als `CoreError`, IDs als `String`):
  - `pair_with_base(code, device_name) -> PairedBaseInfo { base_id, address, paired_at_ms }`, `paired_base() -> Option<PairedBaseInfo>`, `unpair_base()`, `is_pair_code(text) -> bool`, `outbox_dir() -> String`, `refresh_waiting() -> bool`
  - `tour_transfers() -> Vec<TourTransferInfo { track_id, status, missing: u32, in_batch }>`; `status` ist `not_sent`, `sent`, `incomplete`, `updates`, `waiting` oder `deleted_in_base`
  - `send_tours(tours: Vec<TourToSendInput { track_id, utc_offset_min }>, batch: bool, observer: Arc<dyn SendObserver>) -> SendSummaryInfo { tours: Vec<SentTourInfo { track_id, status, missing, error }>, stopped }`, `pause_sending()` und `cancel_sending()` (ohne laufendes Senden ohne Wirkung und ohne Folgen für das nächste)
  - `#[uniffi::export(with_foreign)] pub trait SendObserver: Send + Sync { fn on_progress(&self, progress: SendProgressInfo); }` mit `SendProgressInfo { track_id, index: u32, total: u32, phase, done_bytes: u64, total_bytes: u64 }`; `phase` ist `comparing`, `packing`, `uploading` oder `importing`
- `CoreListener` ändert sich nicht.

- [ ] **Step 1: Tests schreiben:** `pair_and_send_through_ffi` (gegen einen echten Server; Fortschritt kommt, Status `sent`), `cancel_from_observer` (Abbruch aus `on_progress` heraus blockiert nicht), `cancel_before_send_has_no_effect`, `pair_code_is_recognised`, `error_codes_are_stable`.
- [ ] **Step 2:** `cargo test -p core-ffi --test transfer` → schlägt fehl.
- [ ] **Step 3: Implementieren** und README ergänzen: Koppeln, Senden, Rückfragen, „Beim Start von Base einschalten“, fehlende Verschlüsselung, neue Umgebungsvariablen, `tour-send` und `share-serve --pair`. „nur ausliefert (nur lesen, nur `GET`)“ gilt dort künftig nur ohne gekoppeltes Gerät und ohne offene Kopplung.
- [ ] **Step 4:** `cargo test --workspace`, Clippy, `cargo fmt --all --check` und `(cd apps/base/ui && pnpm build)` → alles grün. Auf Linux `cargo check -p core-app -p core-ffi --target aarch64-linux-android`, wenn NDK und Ziel installiert sind; sonst prüft das die CI nach dem Push, und die Übergabe nennt es als offen.
- [ ] **Step 5: Übergabe schreiben,** aufgebaut wie `2026-11-27-uebergabe-tour-schritt3-mac.md`: erledigte Tasks mit Commits, FFI mit Dauer und Thread-Regeln, alle Fehlercodes, Testserver, offene Punkte.
- [ ] **Step 6: Commit** `Expose tour transfer to Trail and document it`.
- [ ] **Step 7: Anhalten.** Dem Nutzer die Befehle für einen Test von Hand geben: Base mit einem neuen Ordner aus `mktemp -d` und `OUTDOOR_PAIR_CODE_COPY=1` starten, mit `tour-send` koppeln, senden, unterbrechen und fortsetzen. Dann nach dem Push für den Mac und nach der CI fragen.

---

## Meilenstein 2: Trail (Mac)

Vor Task 9 auf dem Mac: Branch holen, `apps/trail/scripts/build-core.sh`, dann `xcodegen generate` in `apps/trail`. Nach jeder neuen Datei wieder `xcodegen generate`. Tests laufen mit `apps/trail/scripts/test.sh`.

### Task 9: Trail: Kopplung und Sendevorgang

**Files:**
- Create: `apps/trail/ZeroGridTrail/Transfer/{TransferController,TransferMessages,LocalNetworkCheck,PairingSection}.swift`, `apps/trail/ZeroGridTrailTests/TransferControllerTests.swift`
- Modify: `apps/trail/project.yml`, `apps/trail/ZeroGridTrail/{ZeroGridTrailApp,AppStart}.swift`, `apps/trail/ZeroGridTrail/Core/CoreHost.swift`, `apps/trail/ZeroGridTrail/Regions/{RegionsScreen,ScanSheet}.swift`

**Interfaces:**
- Consumes: die FFI aus Task 8.
- Produces:
  - `protocol TransferCore: Sendable` mit den FFI-Aufrufen; `CoreApp` erfüllt es, Tests nehmen einen Ersatz.
  - `@MainActor final class TransferController: ObservableObject` mit `@Published private(set) var base: PairedBaseInfo?`, `states: [String: TourTransferInfo]`, `progress: SendProgressInfo?`, `sending: Bool`, `@Published var message: String?`, `var batchCount: Int` und `pair(_ code: String) async`, `unpair()`, `refresh()`, `listOpened() async`, `send(_ track: TrackSummary) async`, `sendNew(_ tracks: [TrackSummary]) async`, `cancel()`, `enteredBackground()`
  - `protocol ScreenKeeping` (`isIdleTimerDisabled`), `protocol BackgroundTime` (`beginBackgroundTask`/`endBackgroundTask`), `protocol LocalNetworkChecking { func denied(_ address: String) async -> Bool }`; die echte Prüfung nutzt `NWConnection` und `NWPath.UnsatisfiedReason.localNetworkDenied`, höchstens 2 s und nur nach `transfer_unreachable`
- `NSLocalNetworkUsageDescription`: „Lädt Karten und Routen von ZeroGrid Base im Heimnetz und sendet Touren dorthin.“ `NSCameraUsageDescription` nennt zusätzlich die Kopplung mit Base. Gerätename: `UIDevice.current.name`.
- Texte für Fehler:

| Code | Text |
|---|---|
| `transfer_unreachable` | „Base ist nicht erreichbar. Ist die Freigabe in Base eingeschaltet?“ |
| lokales Netz verboten | „Trail darf nicht auf das lokale Netz zugreifen. Erlaube es in den Einstellungen unter ZeroGrid Trail.“ |
| `transfer_interrupted`, `paused` | „Verbindung unterbrochen. Tippe noch einmal auf Senden, um fortzusetzen.“ bzw. „Senden unterbrochen. Tippe noch einmal auf Senden, um fortzusetzen.“ |
| `transfer_not_paired`, `transfer_wrong_base` | „Base kennt dieses iPhone nicht mehr. Kopple es neu.“ bzw. „Unter dieser Adresse meldet sich nicht deine Base. Scanne den Karten-Code in Base neu.“ |
| `transfer_base_full`, `export_no_space` | „Base hat nicht genug freien Speicher.“ bzw. „Nicht genug freier Speicher für das Paket.“ |
| `transfer_version` | „Trail und Base passen nicht zusammen. Aktualisiere beide Apps.“ |
| `transfer_pair_code`, `_expired`, `_used` | „Das ist kein Kopplungscode von Base.“, „Der Code ist abgelaufen. Erzeuge in Base einen neuen.“, „Der Code wurde schon benutzt. Erzeuge in Base einen neuen.“ |
| `transfer_rejected`, alle anderen | „Base konnte die Tour nicht übernehmen.“ bzw. „Senden ist fehlgeschlagen.“ |
| `cancelled` | keine Fehlermeldung |

- [ ] **Step 1: Tests schreiben:** `testPairUsesDeviceName`, `testMapCodeIsNotAPairCode`, `testEveryCodeHasItsText` (jede Zeile der Tabelle), `testLocalNetworkCheckedOnlyWhenUnreachable`, `testScreenSettingIsRestored` (vorher `true` und vorher `false`, nach Erfolg, Fehler und Abbruch), `testBackgroundPausesAndEndsTaskOnce` (auch wenn die Zeit abläuft), `testOnlyOneSendAtATime`, `testListOpenedAsksOnlyWhenWaiting`, `testOutboxIsExcludedFromBackup` und `testSendUsesOffsetAtTourStart` (Sommer- und Winterzeit).
- [ ] **Step 2:** `apps/trail/scripts/test.sh` → die neuen Tests schlagen fehl.
- [ ] **Step 3: Implementieren.** Netz- und Sendeaufrufe laufen in `Task.detached`, Fortschritt kommt höchstens 10-mal je Sekunde auf den Main-Actor, der letzte Stand immer. Beim Wechsel in den Hintergrund beginnt Trail die Hintergrundzeit. Läuft sie ab, ruft es `pauseSending()` auf und beendet sie genau einmal, ebenso wenn das Senden vorher fertig ist. `isExcludedFromBackup` wird bei jedem App-Start für `outboxDir()` gesetzt. `PairingSection` steht bei den Karten unter der Adresse von Base: „Mit Base koppeln“ oder „Mit Base gekoppelt“ mit „Kopplung aufheben“ (nach Rückfrage, nicht während des Sendens). `ScanSheet` bekommt Titel, Hinweis und Prüfung als Parameter. Ohne Kamera lässt sich der Kopplungscode nicht eintippen, deshalb fehlt dort der Hinweis auf „Adresse eingeben“.
- [ ] **Step 4:** `apps/trail/scripts/test.sh` → PASS.
- [ ] **Step 5: Commit** `Pair Trail with Base and run transfers`.

### Task 10: Trail: Senden und Status in der Tourliste

**Files:**
- Create: `apps/trail/ZeroGridTrail/Transfer/TransferViews.swift`, `apps/trail/ZeroGridTrailUITests/TransferUITests.swift`
- Modify: `apps/trail/ZeroGridTrail/Recording/{TracksList,TrackDetailView}.swift`, `apps/trail/ZeroGridTrailTests/TransferControllerTests.swift`, `apps/trail/ZeroGridTrail/AppStart.swift`, `apps/trail/scripts/test.sh`

**Interfaces:**
- Consumes: `TransferController` (Task 9).
- Produces: `TransferStatusLabel`, `SendTourButton`, `SendNewToursButton`, `SendProgressView`; Kennungen `tour-send`, `tours-send-new`, `send-cancel`, `send-status-<track-id>`, `pair-scan`; Startargument `-pairCode <code>` nur zusammen mit `-selftest`.
- Texte: „An Base senden“, „Neue an Base senden ({n})“ (nur mit Kopplung und n > 0), „Abbrechen“; Phasen „Wird mit Base abgeglichen …“, „Paket wird gebaut …“, „Wird gesendet … {p} %“, „Base importiert …“, beim Sammelsenden mit „Tour {i} von {n}“ davor; Status „nicht gesendet“, „gesendet“, „{n} Fotos oder Notizen nicht übernommen“ (Einzahl: „1 Foto oder Notiz nicht übernommen“), „Neues seit dem Senden“, „In Base bestätigen“, „In Base gelöscht“; unvollständig heißt in der Liste „Unvollständig gesendet“, in der Tour zusätzlich die Anzahl. Zusammenfassung mit den Teilen, die nicht 0 sind: „{n} gesendet“, „{n} unvollständig“, „{n} in Base bestätigen“, „{n} in Base gelöscht“, „{n} fehlgeschlagen“, getrennt durch „ · “; hat das Sammelsenden vorzeitig aufgehört, steht danach der Grund.

- [ ] **Step 1: Tests schreiben.** Einheit: `testBatchCountUsesInBatch`, `testSummaryText` (alle Teile, Einzahl, Stopp mit Grund), `testStatusTexts`, `testProgressOfEmptyPackageIsZero`, `testSendWithoutPairingOpensScannerAndDoesNotSend`. UI, gegen `share-serve --pair` auf dem Mac: `testSendSingleTour`, `testSendNewToursAndCountDisappears`, `testCancelKeepsTourUnsent` (mit großem Testfoto) und `testStatusSurvivesRestart`. Der Server bekommt je Test einen neuen Ordner. `test.sh` startet und beendet ihn wie die vorhandenen `share-serve` (Port `SHARE_PORT + 2`) und gibt den Code nur an die Tests weiter. Jeder Test braucht einen neuen Server, weil der Code nur einmal gilt; die vier Tests nutzen deshalb vier Server auf aufeinanderfolgenden Ports.
- [ ] **Step 2:** `apps/trail/scripts/test.sh` → die neuen Tests schlagen fehl.
- [ ] **Step 3: Implementieren.** `SendTourButton` steht über „Tour exportieren“ und ist mindestens 56 pt hoch. Nach Aufzeichnung, Umbenennen, Änderungen an Abschnitten oder Medien und nach dem Löschen wird der Status neu gelesen, außerhalb des Main-Threads; veraltete Ergebnisse werden verworfen. „An Base senden“ ohne Kopplung öffnet den Scanner, danach muss man noch einmal tippen. Exportieren und Senden sperren sich nicht gegenseitig. Hell und OLED-Dunkel sowie große Schrift prüfen.
- [ ] **Step 4:** `apps/trail/scripts/test.sh` → PASS.
- [ ] **Step 5: Commit** `Send tours to Base from Trail's list and details`.

### Task 11: Abnahme mit iPhone und echter Base

**Files:**
- Modify: `README.md` (iOS-Teil), `docs/superpowers/plans/2026-11-30-uebergabe-touren-trail-mac.md` (Ergebnis)

- [ ] **Step 1:** Auf Linux alle Prüfungen aus Task 8, Step 4, und alle Selbsttests aus Task 7, Step 4, noch einmal auf dem letzten Stand; auf dem Mac `apps/trail/scripts/test.sh` → alles grün.
- [ ] **Step 2: Mit dem Nutzer testen,** Base mit einem neuen Testordner aus `mktemp -d`. Vorher kopiert der Nutzer wichtige Touren in Trail als Export.
  - koppeln, eine kleine Tour senden, „Anzeigen“ antippen; danach mehrere gesammelt senden
  - eine Tour mit 200–300 MB senden, dabei einmal WLAN aus, einmal Trail im Hintergrund und einmal Base neu starten; sie setzt jedes Mal fort und erscheint genau einmal
  - eine geänderte und eine in Base gelöschte Tour senden, jeweils „Ja“ und „Nein“; eine Frage bleibt nach dem Neustart von Base
  - beim Empfang eine Notiz derselben Tour schreiben; beim Senden eine Aufzeichnung laufen lassen
  - die Adresse von Base wechseln und den Karten-Code neu scannen; danach klappt das Senden
  - das Gerät in Base entfernen; Trail rät zum erneuten Koppeln
  - Zugriff aufs lokale Netz verbieten und wieder erlauben
  - in Trail und Sky eine Karte von Base laden, auch während eine Tour gesendet wird; Export und Import als Datei gehen weiter
- [ ] **Step 3:** Ergebnisse und offene Punkte eintragen. Fehler zuerst mit einem Test nachstellen, dann beheben. **Commit** `Record the acceptance of tour transfer`.
- [ ] **Step 4: Anhalten.** Review des ganzen Branchs, danach `superpowers:finishing-a-development-branch`. Push, PR und Merge nur nach Rückfrage. Als Nächstes kommt das Design für Sky → Base.
