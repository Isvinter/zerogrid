# ZeroGrid Server – Kartenbibliothek: Umsetzungsplan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Ein eigenständiges Programm `zerogrid-server` liefert eine Bibliothek fertiger Kartenpakete aus; Base veröffentlicht Regionen dorthin; Trail und Sky bekommen eine zweite Adresse für den Server.

**Architecture:** Der Server (Axum auf Tokio) hält die Bibliothek als Ordner mit einem Ordner je Version und einem daraus erzeugten `catalog.json` im heutigen Format; Schreiben läuft über `/api/v1` mit einem Schlüssel. Base bekommt in `core-app` einen Upload-Client und im Bereich „Karten“ den Abschnitt „Server“. Das Zusammenführen zweier Kataloge liegt in `core-maps` und wird von `core-app` (Trail) und von Sky benutzt.

**Tech Stack:** Rust 1.90, Axum 0.8, Tokio, `tokio-util`, `toml`, `clap`, `sha2`, `rustix` (statvfs), `ureq` (Client), Tauri + TypeScript (Base), SwiftUI (Trail), Tauri + JS (Sky).

**Spec:** `docs/superpowers/specs/2026-12-03-server-kartenbibliothek-design.md` – vor jeder Aufgabe lesen.

## Global Constraints

- Code, Kommentare und Commit-Messages englisch; Texte der Oberflächen deutsch, im Stil der vorhandenen.
- Workspace-Lints gelten: kein `unwrap()`/`expect()`/`panic!` außerhalb von Tests; eigene Fehlertypen mit `thiserror`.
- Vor jedem Commit: `cargo fmt --all -- --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`; wenn Sky berührt ist zusätzlich `cargo test -p vario-app`. Exit-Status nicht durch Pipes verdecken.
- Der Server muss sich für `x86_64-unknown-linux-musl` bauen lassen (`musl-tools` und das Ziel sind installiert).
- Katalog- und Manifestformat bleiben `format: 1`; `core-maps::RegionManifest`/`Catalog` sind die einzige Definition.
- Der Server speichert `manifest.json` Byte für Byte, wie es hochgeladen wurde.
- Standard `listen = "127.0.0.1:8770"`, `keep_old_hours = 24`, `min_free_mb = 1024`, `upload_key` mindestens 32 Zeichen, liegen gebliebene Uploads nach 7 Tagen weg.
- Der Schlüssel erscheint nie im Protokoll, in Fehlermeldungen oder in Selbsttest-Ausgaben.
- Tests und Selbsttests arbeiten nur in Wegwerf-Ordnern, nie in den echten Daten (`/mnt/data_ssd/...`, `data/`).
- Arbeit auf dem Branch `feature/server-library`, PR; nach jedem Meilenstein anhalten und zeigen; pushen nur nach Rückfrage.
- Trail (Swift) und die iOS-Seite von Sky lassen sich hier nicht bauen: klar benennen, was nur unter Linux geprüft wurde.

## Review Focus

1. **Platte läuft während eines `PUT` voll** (trotz Vorprüfung, z. B. zwei Uploads): Der Server antwortet `507`, läuft weiter, der Upload bleibt fortsetzbar. → Test in Aufgabe 3.
2. **Server wird mitten im Upload oder zwischen Verschieben und Katalog-Schreiben beendet:** Nach dem Neustart ist der Upload fortsetzbar bzw. die Version steht im Katalog; nie ein halbes Paket. → Tests in Aufgabe 2 und 3.
3. **Uhr des Surface springt** (leere Pufferbatterie): Ein „ersetzt am“-Zeitpunkt in der Zukunft darf weder sofort löschen noch ewig aufbewahren. → Test in Aufgabe 2.
4. **Adresse und Schlüssel in Base ungenau eingegeben:** mit/ohne `http://`, Schrägstrich am Ende, Leerzeichen; Adresse zeigt auf die Heimnetz-Freigabe statt auf den Server; Schlüssel falsch. Erwartet: je eine eigene, verständliche Meldung („kein ZeroGrid-Server“, „Schlüssel falsch“), nicht „nicht erreichbar“. → Tests in Aufgabe 5.
5. **Region ändert sich auf der Platte zwischen Manifest und Datei** (Datei kürzer/länger als im Manifest) oder das Manifest nennt eine Datei doppelt bzw. `manifest.json` selbst: Base bricht mit klarer Meldung ab, der Server lehnt ab. → Tests in Aufgabe 3 und 5.

---

## Dateien

| Datei | Aufgabe |
|---|---|
| `Cargo.toml` (Workspace) | `apps/server` in `members` und `default-members`; neue Workspace-Abhängigkeiten |
| `crates/core-maps/src/manifest.rs`, `lib.rs` | `is_plain_name` öffentlich, `CatalogEntry::of` |
| `crates/core-maps/src/sources.rs` (neu) | mehrere Kataloge lesen und zusammenführen |
| `crates/core-maps/src/fetch.rs` | Fetcher mit eigener Verbindungs-Wartezeit |
| `crates/core-maps/src/store.rs` | öffentliche Regionssperre |
| `apps/server/src/config.rs` | TOML lesen und prüfen |
| `apps/server/src/library.rs` | Bibliothek auf der Platte (ohne HTTP) |
| `apps/server/src/http.rs` | Router und Handler |
| `apps/server/src/lib.rs`, `main.rs` | `serve`, Kommandozeile |
| `apps/server/zerogrid-server.service`, `apps/server/server.example.toml` | Betrieb |
| `crates/core-app/src/publish.rs` (neu) | Einstellungen, Upload-Client, Zustände |
| `apps/base/src-tauri/src/publish.rs` (neu) | Kommandos, Warteschlange, Ereignisse |
| `apps/base/ui/src/publish.ts` (neu), `regions.ts`, `api.ts`, `index.html`, `i18n/de.ts`, `diagnostics.ts` | Oberfläche und Selbsttest |
| `crates/core-app/src/regions.rs`, `crates/core-ffi/src/share.rs` | zweite Adresse im Kern |
| `apps/trail/ZeroGridTrail/Regions/*` | Feld „Server“ |
| `apps/sky/src-tauri/src/share.rs`, `lib.rs`, `ui/index.html`, `ui/app.js` | Feld „Server“ |
| `README.md`, `PLAN.md`, `apps/sky/CLAUDE.md` | Doku |

---

# Meilenstein 1: Server

### Task 1: Gerüst, Konfiguration, Hilfen in `core-maps`

**Files:**
- Modify: `Cargo.toml`, `crates/core-maps/src/manifest.rs`, `crates/core-maps/src/lib.rs`
- Create: `apps/server/Cargo.toml`, `apps/server/src/{lib.rs,main.rs,config.rs}`, `apps/server/server.example.toml`
- Test: `apps/server/src/config.rs` (Unit-Tests), `crates/core-maps/src/manifest.rs` (Unit-Tests)

**Interfaces:**
- Produces (`core-maps`):
  - `pub fn is_plain_name(name: &str) -> bool` (bisher privat, unverändert)
  - `impl CatalogEntry { pub fn of(manifest: &RegionManifest, path: String) -> CatalogEntry }` – übernimmt `id`, `name`, `bbox`, `version`, `size`, `template`, `group`
- Produces (`zerogrid-server`):
  - `pub struct Config { pub listen: SocketAddr, pub library: PathBuf, pub upload_key: String, pub keep_old_hours: u64, pub min_free_mb: u64 }`
  - `impl Config { pub fn parse(toml: &str) -> Result<Config, ConfigError>; pub fn load(path: &Path) -> Result<Config, ConfigError> }`
  - `pub fn new_key() -> String` – 32 zufällige Bytes (`getrandom`) als 64 Hex-Zeichen
  - Kommandozeile (`clap`): `zerogrid-server --config <file>` und `zerogrid-server new-key`

- [ ] **Step 1: Tests für `Config::parse` schreiben** (schlagen fehl)

```rust
#[test] fn defaults_apply() {
    let c = Config::parse("library = \"/tmp/lib\"\nupload_key = \"0123456789abcdef0123456789abcdef\"").unwrap();
    assert_eq!(c.listen.to_string(), "127.0.0.1:8770");
    assert_eq!((c.keep_old_hours, c.min_free_mb), (24, 1024));
}
#[test] fn short_key_is_rejected()      { /* 31 chars -> ConfigError::KeyTooShort */ }
#[test] fn missing_library_is_rejected(){ /* -> ConfigError::Missing("library") */ }
#[test] fn unknown_entry_is_rejected()  { /* "lissten = ..." -> error naming the entry */ }
#[test] fn error_never_shows_the_key()  { /* Display of every ConfigError lacks the key text */ }
#[test] fn new_key_is_64_hex_and_differs() {}
```

- [ ] **Step 2:** `cargo test -p zerogrid-server` → FAIL (Paket fehlt).
- [ ] **Step 3:** Paket anlegen, in `members` und `default-members` eintragen, `config.rs` schreiben (`serde` mit `deny_unknown_fields`). `main.rs`: bei `--config` Konfiguration laden, prüfen, dass `library` existiert oder angelegt werden kann und beschreibbar ist (Probedatei), sonst mit Grund und Exit-Code 2 beenden. `serve` kommt in Aufgabe 3; bis dahin gibt `main` nach der Prüfung „configuration ok“ aus.
- [ ] **Step 4:** `is_plain_name` exportieren, `CatalogEntry::of` mit einem Test (`template`/`group` `None` bleibt `None`).
- [ ] **Step 5:** `cargo test -p zerogrid-server -p core-maps` → PASS; fmt, clippy.
- [ ] **Step 6:** Commit `Add zerogrid-server skeleton with configuration`.

### Task 2: Bibliothek auf der Platte

**Files:**
- Create: `apps/server/src/library.rs`
- Test: `apps/server/tests/library.rs`

**Interfaces:**
- Consumes: `Config`, `core_maps::{RegionManifest, Catalog, CatalogEntry, is_plain_name}`
- Produces (alles synchron, ohne HTTP; `now` kommt als Parameter herein, damit Tests die Uhr stellen):

```rust
pub struct Library { /* root, keep_old, min_free, Mutex for catalog changes */ }
pub struct Received { pub name: String, pub received: u64 }
pub enum LibraryError {
    InvalidManifest(String), AlreadyPublished { same_manifest: bool },
    NoSpace { needed_bytes: u64, free_bytes: u64 }, UnknownUpload, UnknownFile,
    WrongOffset { received: u64 }, TooLarge, FilesRejected(Vec<String>),
    UnknownPackage, Io(std::io::Error),
}
impl Library {
    pub fn open(root: &Path, keep_old: Duration, min_free_bytes: u64, now: SystemTime) -> Result<Library, LibraryError>;
    pub fn catalog_json(&self) -> Result<Vec<u8>, LibraryError>;
    /// Path and length of `manifest.json` or a file the manifest lists; `None` otherwise.
    pub fn package_file(&self, id: &str, version: &str, name: &str) -> Option<(PathBuf, u64)>;
    pub fn begin_upload(&self, manifest_json: &[u8], now: SystemTime) -> Result<(RegionManifest, Vec<Received>), LibraryError>;
    /// File to append to and how many bytes may still come. Fails unless `offset` equals what is there.
    pub fn upload_target(&self, id: &str, version: &str, name: &str, offset: u64) -> Result<(PathBuf, u64), LibraryError>;
    pub fn commit(&self, id: &str, version: &str, now: SystemTime) -> Result<(), LibraryError>;
    pub fn abort_upload(&self, id: &str, version: &str) -> Result<(), LibraryError>;
    pub fn remove_package(&self, id: &str, now: SystemTime) -> Result<(), LibraryError>;
    pub fn cleanup(&self, now: SystemTime) -> Result<(), LibraryError>;
    pub fn free_bytes(&self) -> Result<u64, LibraryError>;
}
```

**Festlegungen:**
- Layout wie in der Spec: `catalog.json`, `packages/<id>/<version>/`, `uploads/<id>/<version>/<datei>.part` plus `manifest.json`.
- `begin_upload` prüft mit `RegionManifest::parse`, zusätzlich: `version` ist `is_plain_name`; kein Dateiname doppelt; keiner heißt `manifest.json`; `size` gleich der Summe der Dateien. Liegt für die `id` ein Upload einer anderen Version oder derselben Version mit anderem Manifest, wird er verworfen. Platz: `free − (Summe − schon empfangen) ≥ min_free`, sonst `NoSpace`.
- `commit`: jede Datei muss die Größe und SHA-256 aus dem Manifest haben. Datei mit falscher Prüfsumme wird gelöscht; fehlende, unvollständige und gelöschte kommen in `FilesRejected`. Stimmt alles: `.part` umbenennen, Ordner nach `packages/<id>/<version>` umbenennen (ein `rename`), vorherige Version als ersetzt markieren, dann Katalog ersetzen (temporäre Datei + `rename`).
- Ersetzt/entfernt markieren: Datei `.retired` im Versionsordner mit Unix-Sekunden. `package_file` liefert sie nie aus, liefert aber die übrigen Dateien einer markierten Version weiter.
- `cleanup` löscht markierte Versionen, wenn `now − retired ≥ keep_old`; liegt `retired` in der Zukunft, wird die Marke auf `now` zurückgeschrieben (nicht löschen). Uploads, deren jüngste Datei älter als 7 Tage ist, werden gelöscht. Leere `<id>`-Ordner auch.
- `open`: Ordner anlegen; fehlt `catalog.json` oder ist sie unlesbar, neu aufbauen: je `id` die höchste nicht markierte Version mit gültigem Manifest. Steht im Katalog eine Version, deren Ordner fehlt, ebenfalls neu aufbauen. Danach `cleanup(now)`.
- Freier Platz über `rustix::fs::statvfs` (`f_bavail * f_frsize`).

- [ ] **Step 1: Tests schreiben** (Hilfsfunktion `package(id, version, files: &[(&str, &[u8])]) -> (Vec<u8> /*manifest*/, …)` baut ein gültiges Manifest mit echten Prüfsummen):

```rust
#[test] fn empty_library_has_empty_catalog()            // {"format":1,"regions":[]}
#[test] fn committed_upload_appears_in_catalog()        // path == "packages/mini/202612010000"; manifest.json byte-identical
#[test] fn upload_resumes_after_reopen()                // write half, drop Library, open again: begin_upload reports the half
#[test] fn wrong_offset_reports_received()
#[test] fn complete_file_allows_no_more_bytes()         // upload_target at offset == size returns remaining 0
#[test] fn bad_checksum_is_rejected_and_file_deleted()  // FilesRejected(["basemap.pmtiles"]), then re-upload and commit ok
#[test] fn incomplete_upload_cannot_be_committed()      // catalog unchanged
#[test] fn new_version_replaces_old_and_old_stays_readable_for_24h()
#[test] fn retired_version_is_deleted_after_24h_not_before()   // now + 23h59m: there; now + 24h: gone
#[test] fn retired_stamp_in_the_future_is_reset_not_deleted()  // Review Focus 3
#[test] fn removed_package_leaves_catalog_at_once()
#[test] fn stale_upload_is_deleted_after_seven_days()
#[test] fn catalog_is_rebuilt_when_missing_or_garbage()
#[test] fn crash_between_move_and_catalog_is_healed_on_open()  // Review Focus 2: move dir by hand, keep old catalog.json, open -> new version listed
#[test] fn same_version_again_is_already_published()    // same_manifest true / false
#[test] fn other_version_discards_running_upload()
#[test] fn manifest_naming_a_file_twice_or_manifest_json_is_invalid()  // Review Focus 5
#[test] fn version_with_slash_or_dots_is_invalid()
#[test] fn package_file_refuses_unlisted_names()        // ".retired", "../x", "x.part"
#[test] fn too_little_space_is_refused()                // min_free_bytes = u64::MAX
```

- [ ] **Step 2:** `cargo test -p zerogrid-server --test library` → FAIL.
- [ ] **Step 3:** `library.rs` schreiben.
- [ ] **Step 4:** Tests → PASS; fmt, clippy.
- [ ] **Step 5:** Commit `Add the package library of the server`.

### Task 3: HTTP – lesen und schreiben

**Files:**
- Create: `apps/server/src/http.rs`; Modify: `apps/server/src/lib.rs`, `main.rs`
- Test: `apps/server/tests/common/mod.rs`, `tests/download.rs`, `tests/upload.rs`

**Interfaces:**
- Consumes: `Library`, `Config`
- Produces:
  - `pub async fn serve(config: Config, listener: tokio::net::TcpListener, shutdown: impl Future<Output = ()> + Send + 'static) -> std::io::Result<()>`
  - Testhilfe `common::TestServer::start() -> TestServer { pub url: String, pub key: String, pub dir: TempDir }` (Port 0, eigener Thread mit Tokio-Runtime) und `TestServer::restart(&mut self)`.
- HTTP-Vertrag (ihn benutzt Aufgabe 5):

| Anfrage | Erfolg | Fehler (immer `{"error":"<code>", …}`) |
|---|---|---|
| `GET /catalog.json` | 200, JSON | – |
| `GET /packages/{id}/{version}/{file}` | 200 mit `Content-Length`; mit `Range: bytes=<n>-` 206 und `Content-Range`; `Accept-Ranges: bytes` | 404; 416 wenn `n` > Länge; andere Range-Formen → 200 ganz |
| `GET /api/v1/status` | 200 `{"api":1,"server":"<CARGO_PKG_VERSION>","free_bytes":N}` | – |
| `POST /api/v1/uploads` (Inhalt: Manifest, höchstens 1 MiB) | 200 `{"id","version","files":[{"name","received"}]}` | 400 `invalid_manifest` + `reason`; 409 `already_published` + `same_manifest`; 507 `no_space` + `needed_bytes`, `free_bytes` |
| `PUT /api/v1/uploads/{id}/{version}/{file}?offset=<n>` | 200 `{"received":N}` | 404 `unknown_upload`/`unknown_file`; 409 `wrong_offset` + `received`; 413 `too_large`; 507 `no_space` |
| `POST /api/v1/uploads/{id}/{version}/commit` | 200 `{"published":true}` | 404; 422 `files_rejected` + `files` |
| `DELETE /api/v1/uploads/{id}/{version}` | 204 | 404 |
| `DELETE /api/v1/packages/{id}` | 204 | 404 `unknown_package` |
| alles unter `/api/v1` außer `status`, ohne oder mit falschem `Authorization: Bearer <key>` | – | 401 `unauthorized` |

**Festlegungen:**
- Dateien selbst ausliefern (`tokio::fs::File`, `seek`, `tokio_util::io::ReaderStream`), kein `tower-http`.
- `PUT` schreibt den Inhalt stückweise an die `.part`-Datei; bricht die Verbindung ab, bleiben die geschriebenen Bytes (das ist das Fortsetzen). Mehr Bytes als erlaubt → abbrechen, Überschuss nicht schreiben, 413. Schreibfehler `ENOSPC` → 507.
- `commit` rechnet die Prüfsummen in `spawn_blocking`.
- Schlüsselvergleich in konstanter Zeit (beide Seiten erst mit SHA-256 hashen, dann vergleichen).
- Grenzen: höchstens 64 gleichzeitige Verbindungen; 30 s für den Anfragekopf; ein `PUT`, bei dem 60 s kein Byte kommt, wird beendet.
- Protokoll: je Anfrage eine Zeile auf stdout `<RFC3339> <method> <path> <status> <bytes> <ms>`; die Query bleibt drin, Header nie.
- `main`: `serve` mit Ende bei `SIGTERM`/Strg-C; stündlich `cleanup`.

- [ ] **Step 1: Tests schreiben.** `download.rs` benutzt den echten Code der Apps:

```rust
#[test] fn region_installs_through_core_maps()
    // publish fixtures/regions/mini via the HTTP API, then RegionStore::open(tmp).install(&server.url, "mini", &DefaultFetcher::new(), ..) -> installed, is_complete
#[test] fn interrupted_download_resumes_with_range()
    // cancel after first progress, install again -> ok; server log/test hook saw a 206
#[test] fn running_download_survives_a_new_version()
    // fetcher wrapper pauses mid-body; publish version 2; resume -> install returns version 1, catalog lists version 2
#[test] fn range_past_the_end_is_416()
#[test] fn unlisted_file_and_traversal_are_404()        // "/packages/mini/1/.retired", "/packages/../catalog.json", "%2e%2e"
```

`upload.rs` (mit `ureq` gegen `TestServer`):

```rust
#[test] fn full_upload_and_commit()
#[test] fn upload_resumes_after_dropped_connection()    // send half the body, close socket; POST /uploads reports the half; PUT rest
#[test] fn upload_resumes_after_server_restart()        // Review Focus 2
#[test] fn wrong_offset_is_409_with_received()
#[test] fn too_many_bytes_is_413_and_nothing_extra_is_kept()
#[test] fn corrupted_file_is_422_then_reupload_works()
#[test] fn missing_or_wrong_key_is_401()                // for POST, PUT, commit, both DELETEs; status works without
#[test] fn key_never_appears_in_any_response_or_log()
#[test] fn manifest_larger_than_1_mib_is_refused()
#[test] fn disk_full_during_put_is_507_and_server_keeps_running()
    // Review Focus 1: uses `#[doc(hidden)] pub fn Library::fail_writes_after(&self, bytes: Option<u64>)`,
    // which makes the upload writer return ENOSPC after that many bytes (TestServer hands out
    // its Arc<Library>); then clear it and resume -> commit ok
#[test] fn removed_package_leaves_catalog_and_is_404_for_unknown_id()
```

- [ ] **Step 2:** Tests → FAIL.
- [ ] **Step 3:** `http.rs`, `serve`, `main` schreiben.
- [ ] **Step 4:** Tests → PASS; fmt, clippy.
- [ ] **Step 5:** Commit `Serve and accept packages over HTTP`.

### Task 4: Betrieb, musl-Bau, Doku – Ende Meilenstein 1

**Files:**
- Create: `apps/server/zerogrid-server.service`
- Modify: `apps/server/server.example.toml`, `README.md` (neuer Abschnitt „ZeroGrid Server“), `PLAN.md` (Abschnitt 8.2: Stand und Verweis auf die Spec)

- [ ] **Step 1:** systemd-Unit: eigener Benutzer `zerogrid`, `ExecStart=/usr/local/bin/zerogrid-server --config /etc/zerogrid/server.toml`, `Restart=on-failure`, `ProtectSystem=strict`, `ReadWritePaths=` auf den Bibliotheksordner, `NoNewPrivileges=true`.
- [ ] **Step 2:** README: Bauen, Konfiguration (Tabelle aus der Spec), `new-key`, Start, die `curl`-Beispiele für alle Anfragen, und deutlich: **nicht ins Internet stellen** (kein TLS, Lesen ohne Anmeldung), `listen` nur auf `127.0.0.1`, die VPN- oder Heimnetz-Adresse setzen.
- [ ] **Step 3: musl-Bau wirklich ausführen**

```
cargo build --release -p zerogrid-server --target x86_64-unknown-linux-musl
file "$CARGO_TARGET_DIR/x86_64-unknown-linux-musl/release/zerogrid-server"   # erwartet: "statically linked" (bzw. static-pie)
```

Dann die Datei mit einer Konfiguration in einem Wegwerf-Ordner starten, `curl http://127.0.0.1:8770/api/v1/status` → `{"api":1,…}`, `SIGTERM` → Exit 0. Schlägt der Bau an `ring` fehl: `CC_x86_64_unknown_linux_musl=musl-gcc` setzen und das in der README festhalten.
- [ ] **Step 4: Probe von Hand** mit der fertigen Datei: `fixtures/regions/mini` per `curl` hochladen, `commit`, `catalog.json` ansehen, eine Datei mit `curl -r 100-` holen, Paket entfernen. Ausgabe für den Bericht aufheben.
- [ ] **Step 5:** Commit `Document and package the server`.
- [ ] **Step 6: Anhalten.** Dem Nutzer zeigen: Testergebnisse, musl-Datei (Größe), die Probe aus Step 4. Auf Freigabe warten.

---

# Meilenstein 2: Veröffentlichen aus Base

### Task 5: Upload-Client und Zustände in `core-app`

**Files:**
- Create: `crates/core-app/src/publish.rs`; Modify: `crates/core-app/src/lib.rs`, `error.rs`, `crates/core-maps/src/store.rs`, `crates/core-app/Cargo.toml` (dev-dependency `zerogrid-server`)
- Test: `crates/core-app/tests/publish.rs` (gegen einen echten Server über `zerogrid_server::serve`)

**Interfaces:**
- Consumes: HTTP-Vertrag aus Aufgabe 3.
- Produces (`core-maps`): `impl RegionStore { pub fn lock_region(&self, id: &str) -> Result<RegionLock<'_>, MapsError> }` – der bisherige `BusyGuard`, öffentlich; `install`, `install_local` nehmen ihn schon, `delete` und `set_enabled` bekommen ihn dazu (`MapsError::Busy`).
- Produces (`core-app`):

```rust
pub struct PublishTarget { pub address: String, pub key_set: bool }
pub enum PublishState { NotPublished, Current, ServerOlder, ServerNewer }
pub struct PublishedRegion { pub id: String, pub state: PublishState, pub server_version: Option<String> }
pub struct ServerOnlyRegion { pub id: String, pub name: String, pub version: String, pub size: u64 }
pub enum ServerProblem { Unreachable, NotAServer, WrongKey }
pub struct PublishOverview {
    pub address: String, pub key_set: bool,
    pub problem: Option<ServerProblem>, pub free_bytes: Option<u64>,
    pub regions: Vec<PublishedRegion>, pub server_only: Vec<ServerOnlyRegion>,
}
pub enum PublishPhase { Uploading, Verifying }
pub struct PublishProgress { pub region: String, pub phase: PublishPhase, pub done: u64, pub total: u64 }

impl App {
    pub fn publish_target(&self) -> Result<PublishTarget, AppError>;
    /// Stores both; an empty key keeps the stored one. Returns the normalised address.
    pub fn set_publish_target(&self, address: &str, key: &str) -> Result<PublishTarget, AppError>;
    pub fn publish_overview(&self) -> Result<PublishOverview, AppError>;
    pub fn publish_region(&self, id: &str, replace_newer: bool,
        progress: &mut dyn FnMut(PublishProgress), cancel: &AtomicBool) -> Result<(), AppError>;
    pub fn unpublish_region(&self, id: &str) -> Result<(), AppError>;
}
```

- Neue `AppError`-Fälle mit Codes: `publish_no_server`, `publish_unreachable`, `publish_not_a_server`, `publish_wrong_key`, `publish_server_newer`, `publish_no_space` (mit Bytes), `publish_region_changed`, `publish_rejected` (Dateinamen), `publish_cancelled`, `publish_empty_region`.

**Festlegungen:**
- Einstellungen `publish.server` und `publish.key` in der vorhandenen Einstellungstabelle. Adresse normalisieren wie `normalise_source` in `core-ffi` (`host:port` → `http://host:port/`, Leerzeichen weg, genau ein `/` am Ende). `key_set` statt des Schlüssels: der Schlüssel verlässt den Kern nie wieder.
- `publish_overview`: ohne Adresse leer und `problem: None`. Sonst `GET api/v1/status` (5 s Verbindungs-Wartezeit): Verbindungsfehler → `Unreachable`; Antwort ohne `"api":1` (auch 404, auch HTML) → `NotAServer`. Schlüssel prüfen mit `DELETE api/v1/uploads/-/-`: 401 → `WrongKey`, 404 heißt Schlüssel stimmt. Dann `catalog.json` lesen und mit `store.installed()` vergleichen (Versionen als Text, wie überall). Regionen des Servers, die Base nicht installiert hat, kommen in `server_only`.
- `publish_region`: nimmt `lock_region(id)`; liest `manifest.json` der installierten Region als Bytes; `ServerNewer` ohne `replace_newer` → `publish_server_newer`; Region ohne Dateien oder `size == 0` → `publish_empty_region`. Vor dem Senden jeder Datei die Länge auf der Platte gegen das Manifest prüfen → sonst `publish_region_changed`. Je Datei ein `PUT` ab dem gemeldeten Stand (Body als Reader, wie `core-transfer/src/client.rs`). Auf `wrong_offset` einmal mit dem gemeldeten Stand weitermachen. Bricht die Verbindung ab: bis zu dreimal neu `POST uploads` und fortsetzen, dann `publish_unreachable`. `cancel` wird im Reader geprüft; der Upload bleibt auf dem Server liegen (Fortsetzen beim nächsten Mal). `commit` mit Wartezeit 30 min, Phase `Verifying`; `files_rejected` → die genannten Dateien einmal neu senden und erneut `commit`, danach `publish_rejected`. `already_published` mit `same_manifest: true` gilt als Erfolg.
- Fortschritt höchstens alle 150 ms (wie `PROGRESS_INTERVAL` in `regions.rs`).

- [ ] **Step 1: Tests schreiben**

```rust
#[test] fn overview_without_address_is_empty()
#[test] fn address_is_normalised()            // "  10.8.0.1:8770 ", "http://10.8.0.1:8770", ".../" -> "http://10.8.0.1:8770/"   (Review Focus 4)
#[test] fn unreachable_not_a_server_and_wrong_key_are_told_apart()   // closed port; a core-share ShareServer; wrong key   (Review Focus 4)
#[test] fn states_follow_the_versions()       // NotPublished -> publish -> Current -> bump local version -> ServerOlder -> publish -> Current; server newer -> ServerNewer
#[test] fn published_region_installs_on_a_second_app()   // other App with catalog source = server -> install ok
#[test] fn server_newer_needs_replace_flag()
#[test] fn cancel_keeps_the_upload_and_next_publish_resumes()        // second run sends fewer bytes than the region size
#[test] fn file_changed_on_disk_stops_with_region_changed()          // truncate a file after install   (Review Focus 5)
#[test] fn corrupted_file_on_disk_is_rejected_by_the_server()        // same size, other bytes -> publish_rejected, catalog unchanged
#[test] fn region_is_locked_while_publishing()                       // delete_region during upload -> region_busy
#[test] fn empty_region_cannot_be_published()
#[test] fn hidden_region_can_be_published()                          // set_region_enabled(id, false) first
#[test] fn unpublish_removes_from_catalog_and_keeps_local_region()
#[test] fn server_only_regions_are_listed()
#[test] fn key_is_never_returned()                                   // Debug/Serialize of PublishTarget and PublishOverview lack the key
```

- [ ] **Step 2:** Tests → FAIL. **Step 3:** schreiben. **Step 4:** PASS; fmt, clippy.
- [ ] **Step 5:** Commit `Publish regions from the core to the server`.

### Task 6: Base – Kommandos, Warteschlange, Sperren

**Files:**
- Create: `apps/base/src-tauri/src/publish.rs`; Modify: `main.rs`, `build.rs`, `commands.rs`, `error.rs`, `events.rs`

**Interfaces:**
- Consumes: Aufgabe 5.
- Produces (Tauri-Kommandos, alle `async`, Antworten camelCase):
  - `publish_overview() -> PublishOverview` (dazu `queue: Vec<String>`, `running: Option<PublishProgress>`)
  - `publish_set_target(address: String, key: String) -> PublishOverview`
  - `publish_start(id: String, replace_newer: bool) -> ()` – reiht ein und kehrt sofort zurück
  - `publish_cancel(id: String) -> ()` – läuft gerade: abbrechen; wartet: aus der Schlange nehmen
  - `publish_remove(id: String) -> ()`
  - Ereignisse `publish:progress` (`PublishProgress`) und `publish:done` (`{ region, error: Option<{code, message}> }`)
  - `pub fn is_publishing(app: &AppHandle, id: &str) -> bool` (laufend oder wartend)

**Festlegungen:**
- Zustand `Publisher` in Tauri-State: eine Schlange, ein Arbeitsthread, der startet, sobald etwas eingereiht wird, und endet, wenn sie leer ist. Es läuft nie mehr als ein Upload.
- Sperren in beide Richtungen: `build.rs` lehnt „Neu bauen“/„Aktualisieren“ einer Region ab, die `is_publishing` ist (Code `region_busy`), **bevor** der Bau startet; `publish_start` lehnt ab, wenn diese Region gerade gebaut oder geladen wird. Löschen wird schon durch `lock_region` verhindert; für wartende Regionen prüft `delete` zusätzlich `is_publishing`.
- Beim Beenden von Base (`close.rs`) wird ein laufender Upload abgebrochen; er zählt nicht als ungespeicherte Arbeit.

- [ ] **Step 1:** Unit-Tests für die Schlange in `publish.rs` (ohne Tauri: `Publisher` über eine Funktion `run: Fn(&str, &AtomicBool) -> Result<..>` testbar machen): Reihenfolge; nie zwei gleichzeitig; `cancel` einer wartenden Region; dieselbe Region zweimal eingereiht steht einmal drin; nach Fehler läuft die nächste.
- [ ] **Step 2:** FAIL → schreiben → PASS; Kommandos in `main.rs` eintragen; fmt, clippy.
- [ ] **Step 3:** Commit `Add publish commands and queue to Base`.

### Task 7: Base – Oberfläche und Selbsttest – Ende Meilenstein 2

**Files:**
- Create: `apps/base/ui/src/publish.ts`
- Modify: `apps/base/ui/index.html`, `src/api.ts`, `src/regions.ts`, `src/main.ts`, `src/i18n/de.ts`, `src/diagnostics.ts`, `apps/base/src-tauri/src/selftest.rs`, `commands.rs`, `README.md`

**Interfaces:**
- Consumes: Kommandos und Ereignisse aus Aufgabe 6.
- Produces: `export class PublishPanel { constructor(host: RegionsPanelHost); refresh(): Promise<void>; stateOf(id: string): PublishRow | null; onProgress(p): void; onDone(d): void }`; `RegionsPanel` fragt `stateOf(id)` beim Zeichnen jeder installierten Zeile.

**Oberfläche** (Abschnitt „Server“ unter „Im Heimnetz freigeben“, Aufbau wie im Bild der Spec):
- Felder `publish-address`, `publish-key` (`type=password`, leer mit Platzhalter „gespeichert“, wenn `keySet`), Knopf `publish-check` „Verbindung prüfen“ (speichert und prüft).
- Statuszeile `publish-status`: „✓ verbunden · {frei} frei“ / „Server nicht erreichbar“ / „Unter dieser Adresse antwortet kein ZeroGrid-Server“ / „Schlüssel falsch“.
- In jeder installierten Regionszeile, nur wenn eine Adresse gesetzt ist: Text und Knopf nach Zustand –
  „Nicht auf dem Server“ + „Veröffentlichen“ · „Auf dem Server: aktuell“ + „Vom Server entfernen“ · „Auf dem Server: ältere Version“ + „Aktualisieren“ · „Auf dem Server: neuere Version“ + „Veröffentlichen“ (Rückfrage „Auf dem Server liegt eine neuere Version. Ersetzen?“) · „Wird hochgeladen … {n} %“ + „Abbrechen“ · „Server prüft …“ · „Wartet …“ + „Abbrechen“.
- Bei `problem` sind die Knöpfe ausgegraut (`disabled`, `title` = Statuszeile). Regionen ohne Dateien haben keinen Knopf.
- „Vom Server entfernen“ fragt „{Name} vom Server entfernen? Die Region in Base bleibt.“
- Liste `publish-server-only` „Nur auf dem Server“ (verborgen, wenn leer) mit „Vom Server entfernen“.
- Fehler eines Uploads stehen in der Zeile der Region (Texte je Code aus Aufgabe 5), nicht als Dialog.
- Während eines Uploads sind „Neu bauen“, „Aktualisieren“ und „Löschen“ dieser Region ausgegraut.

**Selbsttest** `OUTDOOR_SELFTEST_PUBLISH=<Adresse>` mit `OUTDOOR_SELFTEST_PUBLISH_KEY`:
- Läuft nur mit Wegwerf-Ordnern (gleiche Prüfung wie `OUTDOOR_SELFTEST_TOURS` in `selftest.rs`); kopiert `fixtures/regions/mini` in den Regionsordner (wie `selftest_flightmap_region`).
- Hilfskommando `selftest_publish_bump() -> String`: setzt `version` im Manifest der installierten `mini` auf einen höheren Wert und lädt den Store neu.
- Ablauf mit echten Mausereignissen (wie die anderen Selbsttests in `diagnostics.ts`): Adresse und Schlüssel eintippen → „Verbindung prüfen“ → Status „verbunden“; „Veröffentlichen“ → Zeile wird „aktuell“; `catalog.json` des Servers per `fetch` nennt `mini`; `bump` → „ältere Version“ → „Aktualisieren“ → „aktuell“; „Vom Server entfernen“ + Rückfrage → „Nicht auf dem Server“; falscher Schlüssel → „Schlüssel falsch“, Knöpfe ausgegraut; Adresse auf einen geschlossenen Port → „Server nicht erreichbar“. Ergebnis als JSON (ohne Adresse und Schlüssel), App beendet sich.

- [ ] **Step 1:** HTML, Texte, `api.ts`, `publish.ts`, Einbau in `regions.ts`/`main.ts`.
- [ ] **Step 2:** Selbsttest schreiben, README-Tabelle der Selbsttests und Abschnitt „Auf den Server veröffentlichen“ ergänzen.
- [ ] **Step 3: Selbsttest ausführen**

```
L=$(mktemp -d); K=$(target/debug/zerogrid-server new-key)
printf 'library = "%s"\nupload_key = "%s"\nlisten = "127.0.0.1:18770"\n' "$L" "$K" > "$L/server.toml"
target/debug/zerogrid-server --config "$L/server.toml" &
T=$(mktemp -d); OUTDOOR_DATA_DIR="$T" OUTDOOR_DATA="$T/data" \
  OUTDOOR_SELFTEST_PUBLISH=127.0.0.1:18770 OUTDOOR_SELFTEST_PUBLISH_KEY="$K" <Base starten wie in der README>
```

Erwartet: JSON mit `"ok": true` und allen Schritten `true`. Zusätzlich `pnpm` Typprüfung/Build der UI wie in der README, `cargo test`, fmt, clippy.
- [ ] **Step 4:** Mit `OUTDOOR_SNAPSHOT` ein Bild des Abschnitts „Server“ erzeugen und ansehen (Zeilen brechen nicht um, Knöpfe sitzen wie bei den vorhandenen).
- [ ] **Step 5:** Commit `Publish regions to the server from Base`.
- [ ] **Step 6: Anhalten.** Dem Nutzer zeigen: Selbsttest-Ergebnis, Bild, und wie er es von Hand ausprobiert (Server lokal starten, in Base eintragen, Südtirol veröffentlichen). Auf Freigabe warten.

---

# Meilenstein 3: Zweite Adresse in Trail und Sky

### Task 8: Kataloge zusammenführen in `core-maps`

**Files:**
- Create: `crates/core-maps/src/sources.rs`; Modify: `lib.rs`, `fetch.rs`
- Test: `crates/core-maps/tests/sources.rs`

**Interfaces:**
- Produces:

```rust
pub struct Offer { pub entry: CatalogEntry, /// The source to install it from.
                   pub source: String }
pub struct SourceError { pub source: String, pub reason: String }
pub struct Offers { pub regions: Vec<Offer>, pub errors: Vec<SourceError> }
/// Reads the catalogs of all non-empty `sources` at the same time and merges them:
/// per id the highest version; on a tie the source that comes first in `sources`.
pub fn read_offers(sources: &[&str], fetcher: &dyn Fetcher) -> Offers;
impl DefaultFetcher { pub fn with_connect_timeout(timeout: Duration) -> DefaultFetcher }
pub const CATALOG_CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
```

- `read_offers` nutzt `std::thread::scope`; `regions` nach `id` sortiert; doppelte gleiche Adressen werden einmal gelesen.

- [ ] **Step 1: Tests** (mit einem Test-Fetcher aus `tests/common`, der je Adresse einen Katalog, einen Fehler oder eine Verzögerung liefert):

```rust
#[test] fn higher_version_wins_whatever_the_order()
#[test] fn equal_version_takes_the_first_source()
#[test] fn one_source_failing_still_lists_the_other()   // errors == [that source]
#[test] fn empty_sources_are_skipped()                  // ["", "b"] reads only b; [] -> empty, no errors
#[test] fn sources_are_read_at_the_same_time()          // two sources each delayed 300 ms -> total < 500 ms
#[test] fn same_address_twice_is_read_once()
```

- [ ] **Step 2:** FAIL → schreiben → PASS; fmt, clippy.
- [ ] **Step 3:** Commit `Merge the catalogs of several sources`.

### Task 9: Zweite Adresse im Kern und in der FFI (Trail)

**Files:**
- Modify: `crates/core-app/src/regions.rs`, `app.rs` (zweiter Fetcher in `Maps`), `crates/core-ffi/src/share.rs`
- Test: `crates/core-app/tests/regions_server.rs` (neu), `crates/core-ffi/tests/share.rs`

**Interfaces:**
- Consumes: Aufgabe 8.
- Produces (`core-app`):
  - `App::server_source() -> Result<String, AppError>`, `App::set_server_source(&str) -> Result<(), AppError>` (Einstellung `maps.server_source`)
  - `RegionsOverview` bekommt `server_source: String` und `server_error: Option<String>`; `source`/`catalog_error` bleiben die von Base.
  - `App::regions()` liest über `read_offers(&[base, server], catalog_fetcher)`; `App::install_region(id)` liest die Angebote erneut und installiert aus `offer.source`.
- Produces (FFI): `CoreApp::server_source()`, `CoreApp::set_server_source(source: String) -> String` (normalisiert wie `set_catalog_source`); `RegionList` bekommt `server_source` und `server_error`.

**Festlegungen:**
- `remote_routes`, `import_route`, `client_of` (Tourenversand) und alles Koppeln benutzen weiter nur `catalog_source()`. Die Serveradresse darf dort nie auftauchen.
- Base setzt `maps.server_source` nie; damit bleibt Base's Regionsliste ohne Server-Angebote (Spec). Das Feld erscheint in Base's Oberfläche nicht.
- Kataloge werden mit `DefaultFetcher::with_connect_timeout(CATALOG_CONNECT_TIMEOUT)` gelesen, Downloads mit dem bisherigen.

- [ ] **Step 1: Tests**

```rust
#[test] fn server_only_region_is_available_and_installs_from_the_server()
#[test] fn newer_on_server_than_on_base_marks_update_and_installs_from_server()
#[test] fn base_down_lists_server_offers_with_catalog_error_set()    // server_error None
#[test] fn server_down_lists_base_offers_with_server_error_set()
#[test] fn routes_and_tour_sending_never_ask_the_server()            // fetcher/test server records requests: none for routes.json, pairing or transfer paths
#[test] fn base_app_without_server_source_behaves_as_before()        // existing regions tests stay green
```

FFI-Test: `set_server_source("10.8.0.1:8770")` gibt `http://10.8.0.1:8770/` zurück; `regions()` trägt beide Felder.
- [ ] **Step 2:** FAIL → schreiben → PASS (auch die bestehenden `regions*.rs`, `route_import.rs`, `transfer_marks.rs`); fmt, clippy.
- [ ] **Step 3:** Commit `Add a server address for map packages to the core`.

### Task 10: Trail – Feld „Server“

**Files:**
- Modify: `apps/trail/ZeroGridTrail/Regions/RegionsController.swift`, `RegionsScreen.swift`, `apps/trail/ZeroGridTrailTests/` (ein Test neben `ShareAddressTests.swift`), `AppStart.swift` (Startargument `-serverSource <url>` wie `-catalogSource`)

**Festlegungen:**
- `RegionsController`: `serverSource`, `serverError`, `setServerSource(_:)` neben den vorhandenen für Base, gleiche Abläufe.
- `RegionsScreen`: unter der Zeile für Base eine Zeile „Server“: ohne Adresse der Text „Noch keine Serveradresse.“ und der Knopf „Adresse eingeben“ (`accessibilityIdentifier("server-type")`); mit Adresse die Adresse (`"server-source"`) und derselbe Knopf. Kein QR-Scan. Eingabe über einen Alert „Adresse des Servers“ wie beim Desktop.
- Hinweise: `serverError` → „Server nicht erreichbar.“; `catalogError` wie bisher. Beide können gleichzeitig stehen; die Liste zeigt trotzdem alles Erreichbare.
- Nicht kompiliert: Swift lässt sich hier nicht bauen. Sorgfältig gegen die vorhandenen Muster in denselben Dateien schreiben und im Commit und in der Übergabe sagen, dass der Mac-Build aussteht.

- [ ] **Step 1:** Swift schreiben. **Step 2:** Übergabe für den Mac nach dem Muster von `docs/superpowers/plans/2026-12-02-uebergabe-fluege-sky-mac.md` als `docs/superpowers/plans/2026-12-03-uebergabe-server-mac.md`: Bindings neu erzeugen, bauen, Tests, Prüfliste auf dem iPhone (Feld setzen, Liste mit Base aus/an, Laden vom Server, Unterbrechen und Fortsetzen, Routen von Base gehen weiter, Tour senden geht weiter).
- [ ] **Step 3:** Commit `Add the server address to Trail (not compiled yet)`.

### Task 11: Sky – Feld „Server“ – Ende Meilenstein 3

**Files:**
- Modify: `apps/sky/src-tauri/src/share.rs`, `lib.rs`, `smoke.rs`, `apps/sky/ui/index.html`, `ui/app.js`, `apps/sky/CLAUDE.md`

**Interfaces:**
- Consumes: Aufgabe 8.
- Produces: Kommandos `get_map_server() -> String`, `set_map_server(source: String) -> Result<String, String>`; `RegionList` bekommt `server_source` und `server_error`; `share::list(store, sources: &[&str], fetcher, downloading)`; `start_download` nimmt die Quelle aus dem Angebot.

**Festlegungen:**
- Datei `map-server.txt` im Konfigurationsordner, neben `map-source.txt`; gleiche Prüfung (`normalise_source`, `check_source`).
- Kataloge mit `CATALOG_CONNECT_TIMEOUT` lesen; den Kommentar „up to the connect timeout of 20 s“ anpassen.
- Koppeln und Flüge senden (`send.rs`) benutzen die Serveradresse nie.
- UI: unter „ZeroGrid Base im WLAN“ ein Feld `set-map-server` mit Label „ZeroGrid Server“, Platzhalter `10.8.0.1:8770`, Knopf `connect-map-server` „Verbinden“; kein QR-Knopf. Hinweis unter der Regionsliste, wenn `serverError` gesetzt ist: „Server nicht erreichbar.“
- Selbsttest: `VARIO_SMOKE_SERVER=<Adresse>` neben `VARIO_SMOKE_SHARE`: trägt die Adresse über das Feld ein, lädt eine Region, die nur der Server anbietet, und meldet die Liste.

- [ ] **Step 1:** Unit-Tests in `share.rs` anpassen und ergänzen: `list` mit zwei Quellen (nur Server, Server neuer, eine Quelle fehlt), `save_server`/`load_server` getrennt von `map-source.txt`.
- [ ] **Step 2:** FAIL → schreiben → `cargo test -p vario-app` PASS; die vier Prüfungen aus `apps/sky/CLAUDE.md`.
- [ ] **Step 3: Selbsttest auf Linux**

```
cargo build -p vario-app && HOME=$(mktemp -d) TMPDIR=$(mktemp -d) VARIO_SMOKE_TEST=1 VARIO_SMOKE_SERVER=127.0.0.1:18770 target/debug/vario-app
```

gegen den `zerogrid-server` aus Aufgabe 7 Step 3, in den vorher `mini` veröffentlicht wurde. Erwartet: Region installiert, kein Skriptfehler.
- [ ] **Step 4:** `apps/sky/CLAUDE.md` (Phasentabelle, Befehle), README (Trail/Sky: Feld „Server“), Mac-Übergabe um Sky ergänzen.
- [ ] **Step 5:** Commit `Add the server address to Sky`.
- [ ] **Step 6: Abschluss.** Ganze Prüfung (fmt, clippy, `cargo test`, `cargo test -p vario-app`, musl-Bau erneut). Anhalten und zeigen. Offen für den Nutzer: Mac-Build von Trail und Sky, und der Test mit echtem iPhone gegen den Server auf dem Entwicklungsrechner (`listen` auf der Heimnetz-Adresse): Laden, Unterbrechen, Fortsetzen.
