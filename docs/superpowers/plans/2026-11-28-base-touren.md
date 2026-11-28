# Base Meilenstein 2: Touren – Umsetzungsplan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Base nimmt Tourpakete aus Trail auf und zeigt sie im Bereich „Touren“ mit Karte, Foto-Pins, Filmstreifen, großer Fotoansicht, Notizen und Transkription. Fotos und Notizen lassen sich hinzufügen, ändern und löschen.

**Architecture:** Die Logik liegt im Rust-Kern (`core-storage`, `core-app`), wie es die Spec für Trail und Base vorsieht: Paket-Import mit festen UUIDs, Zusammenführen nach der Regel „Base ist maßgeblich“, Fotos von der Platte mit EXIF. Die Base-Rust-Seite liefert Bilder und Audio über ein eigenes URI-Schema `media://` mit Vorschaubildern aus `ffmpeg`. Die Transkription ruft `ffmpeg` und `whisper-cli` als externe Programme auf. Die Oberfläche bekommt das Modul `tours.ts` mit Unterteilen für Fotos und Notizen. Die Karte zeigt Tracks, zusammengefasste Foto-Pins (MapLibre-Clustering) und Notiz-Pins.

**Tech Stack:** Rust (rusqlite, zip, neu: `kamadak-exif`), Tauri 2, TypeScript/Vite, MapLibre GL. Externe Programme: `ffmpeg` (installiert), `whisper-cli` aus whisper.cpp (installiert der Nutzer).

**Spec:** `docs/superpowers/specs/2026-11-28-base-ui-touren-design.md`, Abschnitte „Bereich ‚Touren‘“, „Import“, „Zweiter Import derselben Tour“, „Transkription“, „Meilensteine“ 2. Das Paketformat steht in `docs/superpowers/specs/2026-11-26-tour-fotos-notizen-export-design.md`, Abschnitt „Schritt 3“.

## Global Constraints

- Code, Kommentare und Commits auf Englisch, sichtbare Texte auf Deutsch (`i18n/de.ts`).
- Keine neue npm-Abhängigkeit. Einzige neue Rust-Abhängigkeit ist `kamadak-exif` (Lizenz BSD-2-Clause), sie kommt in `about.software`.
- Feste UUIDs aus dem Paket bleiben die Identität von Tour, Abschnitten, Fotos und Notizen.
- **Zweiter Import:** Base ist nach dem ersten Import maßgeblich (Entscheidung des Nutzers).
  - Was Base kennt, bleibt so, wie es in Base ist, auch Gelöschtes (Grabstein).
  - Neu sind nur Medien, deren UUID Base nicht kennt.
  - Eine in Base gelöschte Tour legt Base erst nach Rückfrage neu an.
  - Ein geänderter Track wird erst nach der Rückfrage „Track aus Trail übernehmen?“ ersetzt.
- Dateien aus dem Paket landen nur als `media/<uuid>.<ext>` im Datenordner. Pfade aus der ZIP werden nie als Zielpfad benutzt.
- **Foto-Bezeichnung:** „Foto N · HH:MM“, wobei N die Nummer in zeitlicher Reihenfolge innerhalb der Tour ist. Der Originalname steht nur in den Details. Statt Koordinaten zeigt die Liste „Pause“ oder den Abschnitt.
- Nichts verlässt den Rechner. Eine Ausnahme ist der Download des Sprachmodells, und den stößt der Nutzer ausdrücklich an. Base installiert whisper.cpp nicht selbst, sondern erklärt, was fehlt.
- **Selbsttests** fassen keine echten Daten an: `T=$(mktemp -d)` mit `OUTDOOR_DATA_DIR="$T" OUTDOOR_DATA="$T/data"`. Port 8765 kann von der laufenden Base des Nutzers belegt sein.
- Nach Änderungen am Frontend gilt: `(cd apps/base/ui && pnpm build)`.
- **Ablauf:** Branch `feature/base-tours` von `main`. Am Ende anhalten und zeigen. Push nur nach Rückfrage, PR wie bei Meilenstein 1.

## Review Focus

1. **Eine Datei, die kein Tourpaket ist**, zum Beispiel eine beliebige ZIP, eine ZIP ohne `tour.json` oder eine mit `version` 2. Erwartet: Fehler `tour_package` mit verständlicher Meldung, nichts wird gespeichert, es bleiben keine Dateien in `media/` liegen. (Test in Task 2.)
2. **Eine ZIP mit bösartigen Namen** wie `fotos/../../x.jpg`, oder ein `file` in `tour.json`, das auf etwas außerhalb von `fotos/` und `notizen/` zeigt. Erwartet: Base schreibt nichts außerhalb von `media/`. Das betroffene Medium wird übersprungen. (Test in Task 2.)
3. **Dieselbe ZIP zweimal importiert.** Erwartet: keine doppelten Einträge, beim zweiten Mal `added: 0` und kein „Track geändert“. (Test in Task 2.)
4. **Ein Foto ohne EXIF in einer Tour ohne Zeitstempel.** Erwartet: Das Foto steht im Filmstreifen ohne Pin, die Zeit ist der Beginn der Tour. (Test in Task 3.)
5. **Fehlendes `whisper-cli`, fehlendes Modell, oder die Audiodatei der Notiz ist schon gelöscht.** Erwartet: eine Erklärung statt eines Absturzes. „Transkribieren“ ist ausgegraut, solange kein Audio da ist. (Tests in Task 5 und Task 8.)

---

### Task 1: Speicher: Tracks und Medien mit festen IDs

**Files:**
- Modify: `crates/core-storage/src/storage.rs`, `crates/core-storage/src/media.rs`
- Test: in denselben Dateien (`#[cfg(test)]`), so wie die vorhandenen Tests

**Interfaces:**
- Produces:
  - `Storage::import_track_with_ids(&mut self, id: Uuid, segment_ids: &[Uuid], track: &Track, activity: Activity, stats: &TrackStats, now_ms: i64) -> Result<(), StorageError>`. `import_track` ruft diese Funktion mit neuen v7-IDs auf. `segment_ids.len()` muss gleich `track.segments.len()` sein, sonst `StorageError::Invalid`. Die Variante gibt es schon, sonst wird sie angelegt.
  - `Storage::track_presence(&self, id: Uuid) -> Result<Presence, StorageError>` mit `pub enum Presence { Absent, Live, Deleted }`. Die Funktion berücksichtigt Grabsteine.
  - `Storage::purge_track(&mut self, id: Uuid) -> Result<(), StorageError>` löscht Track, Segmente, Punkte und Medien endgültig. Das ist nur für „neu anlegen“ gedacht.
  - `Storage::replace_segments(&mut self, track: Uuid, segment_ids: &[Uuid], new: &Track, stats: &TrackStats, now_ms: i64) -> Result<(), StorageError>` ersetzt Segmente und Punkte und erhöht `rev`.
  - `Storage::add_media_with_id(&mut self, id: Uuid, media: &NewMedia, transcribed: bool, created_ms: i64, updated_ms: i64) -> Result<(), StorageError>`
  - `Storage::media_known(&self, id: Uuid) -> Result<bool, StorageError>` berücksichtigt Grabsteine.
  - `Storage::set_media_segment(&mut self, id: Uuid, segment: Option<Uuid>, now_ms: i64) -> Result<(), StorageError>`
  - `Storage::clear_media_file(&mut self, id: Uuid, now_ms: i64) -> Result<(), StorageError>` setzt `file = NULL` und erhöht `rev`.
  - **Originalname:** Eine neue Schema-Version ergänzt `track_media.original_name TEXT`, als Migration wie die vorhandenen. `MediaRecord` bekommt `original_name: Option<String>` mit `#[serde(default)]`. Neu ist `Storage::set_media_original_name(&mut self, id: Uuid, name: &str) -> Result<(), StorageError>`. `NewMedia` bleibt unverändert, damit Trail nichts anpassen muss. Pakete aus Trail haben keinen Originalnamen, die Details zeigen ihn nur, wenn er bekannt ist.

- [ ] **Step 1: Tests schreiben.** Einer je Funktion, mit diesen Prüfungen:
  - `import_track_with_ids_keeps_ids`: `segment_ids(id)` ergibt genau die übergebenen IDs.
  - `track_presence_sees_tombstones`: Nach `delete_track` ergibt sich `Deleted`, für eine fremde ID `Absent`.
  - `purge_track_removes_everything`: Danach ist das Ergebnis `Absent`, und `media_known` liefert für die Medien `false`.
  - `replace_segments_swaps_points_and_ids`
  - `media_known_sees_deleted_media`
  - `clear_media_file_keeps_record_and_text`
  - `original_name_survives_reopen`: Eine Datenbank mit alter Schema-Version wird geöffnet und migriert.
- [ ] **Step 2: Laufen lassen. Sie müssen fehlschlagen.**
  Run: `cargo test -p core-storage`
  Expected: Fehler beim Kompilieren, weil es die Funktionen noch nicht gibt.
- [ ] **Step 3: Umsetzen.**
- [ ] **Step 4: Laufen lassen. Sie müssen bestehen.**
  Run: `cargo test -p core-storage`
  Expected: alle grün.
- [ ] **Step 5: Commit.** `git commit -m "Store tracks and media under given ids, see tombstones, purge and replace segments"`

### Task 2: Kern: Tourpaket importieren

**Files:**
- Create: `crates/core-app/src/tour_import.rs` (in `lib.rs` einhängen und die Typen re-exportieren)
- Modify: `crates/core-app/src/error.rs` (neu `AppError::TourPackage(String)` mit Code `"tour_package"`), `crates/core-app/src/media.rs` (Sprachnotiz ohne Datei erlauben, siehe unten)
- Create: `fixtures/tours/src/{a.jpg,b.jpg,c.jpg,d.jpg,voice.m4a}`, kleine Dateien, mit `ffmpeg` erzeugt. Die Befehle stehen als Kommentar im Test. Außerdem `fixtures/tours/zugspitze-mini.zip`, geschrieben von einem `#[ignore]`-Test.
- Test: `crates/core-app/tests/tour_import.rs`

**Interfaces:**
- Consumes: Task 1
- Produces:
  ```rust
  pub enum ImportMode { Default, ReplaceTrack, Recreate }
  #[serde(tag = "kind", rename_all = "snake_case")]
  pub enum TourImport {
      Imported { track: TrackRecord, added: usize },
      Merged { track: TrackRecord, added: usize, track_changed: bool },
      Deleted { track_id: Uuid, name: Option<String> },
  }
  impl App { pub fn import_tour(&self, zip: &Path, mode: ImportMode) -> Result<TourImport, AppError>; }
  pub(crate) fn section_for_time(sections: &[(Uuid, i64, i64)], time_ms: i64) -> Option<Uuid>;
  ```
- Verhalten von `import_tour`:
  1. Lesen und prüfen: `tour.json` mit `format == PACKAGE_FORMAT` und `version == PACKAGE_VERSION`, dazu `track.gpx` über `parse_gpx` mit genau einem Track. Die Anzahl der Segmente muss zu `sections` passen. Sonst kommt `TourPackage` mit Grund, und nichts wird geschrieben.
  2. `track_presence(tour.id)`:
     - `Absent`: Der Track wird mit Tour-ID, Abschnitts-IDs, Name, `tour.activity` und neu berechneter Statistik angelegt (`compute_section_stats` wie in `import_gpx`). Alle Medien kommen dazu. Ergebnis: `Imported`.
     - `Live`: Medien mit unbekannter UUID kommen dazu. `track_changed` ist wahr, wenn sich die Abschnitts-IDs oder die Punktzahl je Abschnitt unterscheiden. Bei `ReplaceTrack` und geändertem Track werden Segmente und Punkte ersetzt (`replace_segments`), und alle lebenden Medien bekommen über `section_for_time` ihren Abschnitt neu. Ergebnis: `Merged`.
     - `Deleted`: Bei `Default` und `ReplaceTrack` passiert nichts, Ergebnis `Deleted`. Bei `Recreate` folgt `purge_track` und dann alles wie bei `Absent`.
  3. **Medien:**
     - Die Datei wird aus der ZIP-Position `fotos/<id>.<ext>` oder `notizen/<id>.m4a` gelesen. Die Position kommt aus `MediaInfo.file`, gilt aber nur, wenn sie genau so aufgebaut ist und `<id>` der eigenen ID entspricht.
     - Die Datei wird nach `media/<id>.<ext>` geschrieben, über eine `.part`-Datei und `rename`.
     - Ein Foto ohne Datei wird übersprungen. Eine Sprachnotiz ohne Datei kommt dazu, wenn sie Text hat.
     - Übernommen werden `time_ms`, `lat`/`lon`, `text`, `transcribed`, `created_at_ms`/`updated_at_ms`. `section_id` wird nur genommen, wenn es den Abschnitt gibt, sonst die ganze Tour.
  4. Schlägt nach dem Schreiben von Dateien etwas fehl, werden die neu geschriebenen Dateien wieder entfernt.
- `section_for_time`: Gesucht ist der Abschnitt, in dessen `[start, end]` die Zeit liegt. Liegt sie in keinem, gilt der letzte Abschnitt mit `start <= time`. Liegt sie vor allen, ist das Ergebnis `None`.
- **Sprachnotiz ohne Datei:** In `check()` in `media.rs` gilt `MediaKind::Voice` auch ohne Datei, solange `text` nicht leer ist. Neu ist außerdem `App::delete_media_audio(&self, id: Uuid) -> Result<MediaDetail, AppError>`:
  - Nur für Sprachnotizen mit Text, sonst `InvalidMedia`.
  - Ruft `clear_media_file` auf und entfernt die Datei.

- [ ] **Step 1: Tests in `tests/tour_import.rs` schreiben.** Jeder Test legt zwei `App` in Temp-Ordnern an. Ein Hilfsbau erzeugt in App A einen Track mit drei Abschnitten (Wandern, Rast mit `SegmentReason::Rest`, Wandern), dazu 4 Fotos (2 in der Rast), 1 Sprachnotiz und 1 Textnotiz. App A exportiert ihn mit `export_tour`. Die Tests:
  - `import_into_empty_base_keeps_ids`: `Imported`, `added == 6`, gleiche Track-, Abschnitts- und Medien-IDs, die Dateien liegen in `media/`.
  - `second_import_adds_nothing`: `Merged { added: 0, track_changed: false }`.
  - `new_media_in_trail_are_added_base_edits_stay`: In B wird ein Text geändert und ein Foto gelöscht, in A kommt ein Foto dazu. Ergebnis: `added == 1`, der Text in B unverändert, das gelöschte Foto bleibt weg.
  - `changed_track_is_reported_then_replaced`: In A wird ein Abschnitt geteilt (`split_section`, gibt es seit PR #11). `Default` liefert `track_changed: true`, und B ist unverändert. `ReplaceTrack` übernimmt die neuen Abschnitts-IDs, und die Medien hängen über die Zeit am richtigen Abschnitt.
  - `deleted_tour_asks_then_recreates`: Nach `delete_track` in B liefert `Default` das Ergebnis `Deleted`. `Recreate` liefert `Imported` mit allen Medien.
  - `not_a_package_is_refused_and_leaves_nothing`: drei Fälle, ZIP ohne `tour.json`, `version: 2` und keine ZIP. Ergebnis jeweils `Err(TourPackage)`, `media/` ist leer, `list_tracks` ist leer.
  - `hostile_paths_are_ignored`: `MediaInfo.file = "fotos/../../evil.jpg"` sowie ein ZIP-Eintrag `../evil.jpg`. Außerhalb von `media/` entsteht keine Datei, das Foto wird übersprungen.
  - `voice_note_without_file_keeps_text`, `delete_media_audio_requires_text`
  - Als Unit-Test in `tour_import.rs`: `section_for_time_picks_containing_then_previous`.
  - Dazu der `#[ignore]`-Test `write_tour_fixture`. Er schreibt mit den Dateien aus `fixtures/tours/src/` die Datei `fixtures/tours/zugspitze-mini.zip`.
- [ ] **Step 2: Laufen lassen. Sie müssen fehlschlagen.** `cargo test -p core-app --test tour_import`. Expected: Fehler beim Kompilieren.
- [ ] **Step 3: Umsetzen.**
- [ ] **Step 4: Laufen lassen. Sie müssen bestehen.** Dann das Fixture erzeugen: `cargo test -p core-app --test tour_import -- --ignored write_tour_fixture`. Expected: alles grün, und `fixtures/tours/zugspitze-mini.zip` existiert (unter 200 KB).
- [ ] **Step 5: Commit.** `git commit -m "Import tour packages into the core, Base keeping its own edits"`

### Task 3: Kern: Fotos von der Platte hinzufügen

**Files:**
- Create: `crates/core-app/src/photos.rs`
- Modify: `Cargo.toml` (Workspace) und `crates/core-app/Cargo.toml`: `kamadak-exif`
- Test: `crates/core-app/tests/photos.rs`

**Interfaces:**
- Consumes: `section_for_time` (Task 2), `add_track_media`
- Produces:
  - `App::add_photo_file(&self, track: Uuid, source: &Path) -> Result<MediaDetail, AppError>`:
    - Kopiert die Datei nach `media/<neue-uuid>.<ext>`; die Endung kommt aus `source` und wird kleingeschrieben. Der Dateiname von `source` wird mit `set_media_original_name` gespeichert.
    - `MediaSource::Library`.
    - **Zeit:** EXIF `DateTimeOriginal` mit `OffsetTimeOriginal`. Ohne Offset gilt die Ortszeit des Rechners.
    - **Ort:** EXIF-GPS. Ohne GPS, aber mit Zeit, nimmt Base die Position des Tracks zu dieser Zeit (`position_at(track, time_ms)`). Diese Position wird linear zwischen den zwei umgebenden Punkten mit Zeit interpoliert. Außerhalb des Zeitraums des Tracks gilt: keine Position.
    - **Abschnitt:** über `section_for_time`.
    - Ohne Zeit: kein Ort, ganze Tour, Zeit ist der Beginn der Tour (das macht schon `add_track_media`).
    - Eine Datei, die kein Bild ist, ergibt `AppError::MediaFile`. Die Endung muss eine von `jpg`, `jpeg`, `png`, `heic`, `heif`, `webp` sein.
  - `pub(crate) fn position_at(track: &Track, time_ms: i64) -> Option<(f64, f64)>`
  - Die Notiz-Funktionen gibt es schon: `add_track_media` mit `Text`/`Typed`, `set_media_text`, `delete_media`. Neu ist nichts.

- [ ] **Step 1: Tests schreiben.** Ein Hilfsbau `jpeg_with_exif(time: Option<&str>, gps: Option<(f64, f64)>) -> Vec<u8>` setzt aus dem Fixture-JPEG ein APP1-Segment zusammen, mit dem `exif::experimental::Writer`. Die Tests:
  - `photo_with_gps_and_time_is_placed_there`
  - `photo_with_time_only_is_placed_on_the_track`: Die Position liegt zwischen den zwei Punkten.
  - `photo_without_exif_has_no_place` (Review Focus 4): `lat == None`, Abschnitt `None`.
  - `photo_in_rest_time_belongs_to_the_rest`
  - `not_an_image_is_refused`
  - `position_at_interpolates_and_stays_inside`
- [ ] **Step 2: Laufen lassen. Sie müssen fehlschlagen.** `cargo test -p core-app --test photos`. Expected: Fehler beim Kompilieren.
- [ ] **Step 3: Umsetzen.**
- [ ] **Step 4: Laufen lassen. Sie müssen bestehen.**
- [ ] **Step 5: Commit.** `git commit -m "Add photos from disk to a tour, placed by EXIF or by time on the track"`

### Task 4: Base: Medien-Schema, Vorschaubilder und Kommandos

**Files:**
- Create: `apps/base/src-tauri/src/media.rs` (URI-Schema), `apps/base/src-tauri/src/tours.rs` (Kommandos)
- Modify: `apps/base/src-tauri/src/main.rs` (Schema registrieren, Kommandos), `apps/base/src-tauri/tauri.conf.json` (`dragDropEnabled` bleibt an), `apps/base/ui/src/api.ts` (Typen und Aufrufe)
- Test: `apps/base/src-tauri/src/media.rs` (`#[cfg(test)]`)

**Interfaces:**
- Consumes: Tasks 2 und 3
- Produces (Rust, Tauri-Kommandos):
  - `tour_import(path: String, mode: ImportMode) -> TourImport`
  - `tour_add_photos(track: Uuid, paths: Vec<String>) -> Vec<MediaDetail>`
  - `note_add(track: Uuid, section: Option<usize>, text: String) -> MediaDetail`
  - `media_set_text(id, text) -> MediaDetail`, `media_delete(id)`, `media_delete_audio(id) -> MediaDetail`
  - `track_detail` liefert jetzt auch `sections` und `media`. Der Kern schickt sie schon mit, nur `api.ts` muss sie typisieren.
- Produces (Schema `media`):
  - `media://localhost/<id>` liefert die Originaldatei mit passendem MIME-Typ (`image/jpeg`, `image/png`, `image/webp`, `audio/mp4`). HEIC/HEIF liefert Base als JPEG, umgewandelt mit `ffmpeg`.
  - `media://localhost/<id>?thumb` liefert ein JPEG, längste Seite 240 px, erzeugt mit `ffmpeg -i <src> -vf scale=240:240:force_original_aspect_ratio=decrease -frames:v 1 -q:v 5`.
  - Beide Umwandlungen liegen im Zwischenspeicher `<data_dir>/media-cache/<id>-thumb.jpg` bzw. `-view.jpg` und werden nur einmal erzeugt.
  - Eine unbekannte ID ergibt 404. Fehlt `ffmpeg`, gibt es 500 mit Text, und die UI zeigt einen Platzhalter.
  - Den Pfad löst Base nur über `App::media_path(id) -> Option<PathBuf>` auf, nie aus der URL. Diese Funktion kommt neu in `core-app`, über `storage.media(id)` und `data_dir.join(file)`.
- Produces (TypeScript in `api.ts`):
  - Typen `SectionDetail`, `MediaRecord`, `MediaDetail` (Felder wie in Rust), `TourImport`, `ImportMode = "default" | "replace_track" | "recreate"`
  - `api.tourImport`, `api.tourAddPhotos`, `api.noteAdd`, `api.mediaSetText`, `api.mediaDelete`, `api.mediaDeleteAudio`
  - `mediaUrl(id: string, thumb = false): string` über `convertFileSrc` wie bei `tiles`

- [ ] **Step 1: Tests schreiben** in `media.rs`:
  - `serves_original_with_mime`
  - `thumb_is_cached_after_first_request`: Der zweite Aufruf ändert die Zeit der Datei nicht.
  - `unknown_id_is_404`
  - `path_in_url_is_never_used`: `media://localhost/../outdoor.sqlite` ergibt 404.
  - Die Tests rufen die reine Funktion `answer(app: &App, cache: &Path, uri: &str) -> Response<Vec<u8>>` auf, nicht Tauri.
- [ ] **Step 2: Laufen lassen. Sie müssen fehlschlagen.** `cargo test -p zerogrid-base media`. Expected: Fehler beim Kompilieren.
- [ ] **Step 3: Umsetzen.** Dazu gehören Kommandos, Schema, die Funktion `media_path` im Kern (mit einem kleinen Test in `core-app`) und die Typen in `api.ts`.
- [ ] **Step 4: Laufen lassen. Sie müssen bestehen.** Außerdem `pnpm typecheck` und `cargo clippy -p zerogrid-base`.
- [ ] **Step 5: Commit.** `git commit -m "Serve tour photos and audio to the Base page and expose the tour commands"`

### Task 5: Base: Transkription mit whisper.cpp

**Files:**
- Create: `apps/base/src-tauri/src/whisper.rs`, `apps/base/src-tauri/tests/fixtures/fake-whisper.sh` (gibt fest `Abzweig zur Hütte ist zu.` aus)
- Modify: `apps/base/src-tauri/src/main.rs`, `apps/base/src-tauri/src/events.rs` (Fortschritt beim Download), `apps/base/ui/src/api.ts`

**Interfaces:**
- Produces:
  - `pub struct WhisperStatus { program: Option<String>, model: bool, model_size_bytes: u64, downloading: Option<f64> }` (Fortschritt 0–1)
  - Programm: `OUTDOOR_WHISPER` oder `whisper-cli` aus `PATH`. Modell: `<data_dir>/models/ggml-large-v3-turbo.bin`.
  - Quelle des Modells: `https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-large-v3-turbo.bin`, überschreibbar mit `OUTDOOR_WHISPER_MODEL_URL`. Heruntergeladen wird mit `ureq` in eine `.part`-Datei, dann folgt `rename`. Ein abgebrochener Download hinterlässt kein halbes Modell.
  - **Kommandos:**
    - `whisper_status() -> WhisperStatus`
    - `whisper_download_model()` meldet Fortschritt über das Event `whisper-progress`
    - `whisper_cancel()`
    - `media_transcribe(id: Uuid) -> MediaDetail`
  - `media_transcribe` arbeitet so:
    1. `ffmpeg -y -i <m4a> -ar 16000 -ac 1 -c:a pcm_s16le <tmp>.wav`
    2. `<whisper> -m <model> -f <tmp>.wav -l de -nt -np`
    3. Die Standardausgabe wird zu einem Text verbunden.
    4. Speichern mit `set_media_transcript`.
  - **Fehlercodes:**
    - `whisper_missing`: Programm fehlt.
    - `whisper_model_missing`: Modell fehlt.
    - `media_no_audio`: Notiz ohne Datei.
    - `transcribe_failed`: Exit-Code ungleich 0, dazu die letzten Zeilen der Fehlerausgabe.
  - Die Spracheinstellung „Deutsch / automatisch“ steht in `settings` unter dem Schlüssel `whisper.language` (`de` | `auto`), Standard `de`. Bei `auto` wird `-l auto` übergeben.

- [ ] **Step 1: Tests schreiben** (Rust, `whisper.rs`):
  - `missing_program_is_reported` mit `OUTDOOR_WHISPER=/nonexistent`
  - `missing_model_is_reported`
  - `transcribes_with_fake_whisper`: Fake-Skript und eine leere Modelldatei, die Fixture-Notiz `voice.m4a` aus Task 2. Ergebnis: Text `Abzweig zur Hütte ist zu.`, `transcribed == true`.
  - `note_without_audio_is_refused`
  - `download_writes_part_then_model`: Ein lokaler `TcpListener`-Server im Test liefert 1 MB. Danach existiert das Modell, eine `.part`-Datei nicht.
  - `cancelled_download_leaves_no_model`
- [ ] **Step 2: Laufen lassen. Sie müssen fehlschlagen.** `cargo test -p zerogrid-base whisper`. Expected: Fehler beim Kompilieren.
- [ ] **Step 3: Umsetzen.**
- [ ] **Step 4: Laufen lassen. Sie müssen bestehen.**
- [ ] **Step 5: Commit.** `git commit -m "Transcribe voice notes locally with whisper.cpp"`

### Task 6: Oberfläche: Tourenliste, Import und Tracks auf der Karte

**Files:**
- Create: `apps/base/ui/src/tours.ts` (Klasse `ToursPanel`)
- Modify: `apps/base/ui/index.html` (`view-tours` neu aufbauen), `apps/base/ui/src/main.ts` (Track-Code von dort nach `tours.ts` verschieben), `apps/base/ui/src/map.ts`, `apps/base/ui/src/i18n/de.ts`, `apps/base/ui/src/style.css`
- Modify: `apps/base/src-tauri/src/commands.rs` und `main.rs` (`selftest_tours() -> Option<String>`, Umgebungsvariable `OUTDOOR_SELFTEST_TOURS=<zip>`)
- Test: `apps/base/ui/src/diagnostics.ts` (`toursSelfTest`)

**Interfaces:**
- Consumes: `api.*` aus Task 4, `Shell`, `openView`
- Produces:
  - `class ToursPanel`:
    - `constructor(view: MapView, host: { showMessage; showError; confirm(text: string): Promise<boolean> })`
    - `refresh(): Promise<void>`
    - `select(id: string | null): Promise<void>`
    - `importPaths(paths: string[]): Promise<void>`, den Weg nehmen Knopf, Drag & Drop und Selbsttest gemeinsam
    - `selected(): TrackDetail | null`
  - `host.confirm` nutzt `ask` aus `@tauri-apps/plugin-dialog`. Das Plugin ist schon eingebunden.
  - **Import nach Dateiendung:**
    - `.zip` wird zu `tourImport(path, "default")`.
    - Bei `Deleted` folgt `confirm(t("tours.import.deleted", {name}))`, bei Ja `"recreate"`.
    - Bei `Merged` mit `track_changed` folgt `confirm(t("tours.import.changed"))`, bei Ja `"replace_track"`.
    - `.gpx` geht über den bisherigen Weg (`trackImportGpx`, mit der Aktivität aus der Rückfrage wie heute).
    - Bilddateien landen per `tourAddPhotos` in der gewählten Tour. Ist keine Tour gewählt, erscheint eine Meldung.
  - **Drag & Drop:** `getCurrentWebview().onDragDropEvent` ruft bei `drop` die Funktion `importPaths` auf, aber nur, solange `shell.current() === "tours"`.
  - **Liste:**
    - Neueste zuerst, jede Tour mit Häkchen, Name und Datum.
    - Der Klick auf eine Zeile wählt die Tour, das Häkchen blendet sie auf der Karte ein. Eine gewählte Tour ist immer eingeblendet.
    - Farben der Reihe nach aus `TOUR_COLORS = ["#d6336c", "#1c7ed6", "#f08c00", "#7048e8", "#2f9e44", "#0c8599"]`.
    - Die IDs `#track-list li[data-id]`, `#track-detail`, `#track-name`, `#track-stats`, `#track-export`, `#track-delete` und `#track-import` bleiben, weil der Aufzeichnungs-Selbsttest sie nutzt.
  - **Reiter** unter der Liste: `#tab-notes` (Task 8) und `#tab-sections`. Abschnitte zeigen Sportart oder „Pause“, Zeit und Länge. Ein Klick hebt den Abschnitt auf der Karte hervor.
  - `MapView`:
    - `setTours(tours: { id: string; color: string; line: Line }[]): void` mit einer Quelle `tours` und einer Linie je Tour in ihrer Farbe. Das ersetzt `SELECTED`.
    - `highlightSection(line: [number, number][] | null): void`
    - `setTrackVisible` blendet jetzt alle Ebenen der Touren ein und aus (Touren, Hervorhebung, in Task 7 auch die Pins).
  - Ein Klick auf eine Tour in der Liste passt die Karte auf sie ein, wie heute `showTrack`.

- [ ] **Step 1: Selbsttest `toursSelfTest(view, zip)` schreiben** (`OUTDOOR_SELFTEST_TOURS=fixtures/tours/zugspitze-mini.zip`):
  ```ts
  await openView("tours");
  await panel.importPaths([zip]);
  report.listed = document.querySelectorAll("#track-list li[data-id]").length === 1;
  await panel.importPaths([zip]);                                  // second time
  report.no_duplicate = document.querySelectorAll("#track-list li[data-id]").length === 1;
  report.sections = document.querySelectorAll("#tab-sections li").length;   // 3
  report.rest_shown = text("tab-sections").includes(t("tours.rest"));
  report.tour_line_on_map = view.tourCount() === 1;
  await openView("plan");  report.tours_hidden_in_plan = !view.isLayerVisible("track");
  await openView("tours"); report.layout_problems = layoutProblems();
  ```
  `ok` verlangt, dass alle Werte stimmen. `view.tourCount()` ist eine Testabfrage in `MapView`. Der Selbsttest bekommt das Panel als Parameter von `runDiagnostics(view, route, tours)`.
- [ ] **Step 2: Laufen lassen. Er muss fehlschlagen.** `OUTDOOR_SELFTEST_TOURS=$PWD/fixtures/tours/zugspitze-mini.zip`. Expected: Der Build scheitert an `tours.ts`.
- [ ] **Step 3: Umsetzen.** Neue Texte in `de.ts`:
  - `"tours.import": "Importieren …"`
  - `"tours.import.deleted": "„{name}“ wurde in Base gelöscht. Neu anlegen?"`
  - `"tours.import.changed": "Der Track hat sich in Trail geändert. Track aus Trail übernehmen? Fotos und Notizen bleiben."`
  - `"tours.import.added": "{count} neue Fotos und Notizen übernommen"`
  - `"tours.rest": "Pause"`
  - `"tours.tab.notes": "Notizen"`
  - `"tours.tab.sections": "Abschnitte"`
  - `"tours.no_selection": "Erst eine Tour wählen"`
  - `"error.tour_package": "Das ist kein Tourpaket von Trail"`
- [ ] **Step 4: Laufen lassen. Er muss bestehen.** Außerdem laufen `OUTDOOR_SELFTEST=fixtures/gpx/real/tour_sylvensteinsee.gpx` und `OUTDOOR_SELFTEST_SHELL=1` grün.
- [ ] **Step 5: Commit.** `git commit -m "List, import and show tours in the Tours section"`

### Task 7: Oberfläche: Foto-Pins, Filmstreifen und große Fotoansicht

**Files:**
- Create: `apps/base/ui/src/photos.ts` (Klasse `PhotoStrip`: Filmstreifen, Ansicht, Hover-Fenster)
- Modify: `apps/base/ui/index.html` (in `#map-wrap`: `#filmstrip`, `#photo-viewer`, `#photo-hover`), `map.ts`, `tours.ts`, `style.css`, `de.ts`
- Test: `diagnostics.ts` (`toursSelfTest` erweitern)

**Interfaces:**
- Consumes: `ToursPanel.selected()`, `mediaUrl`
- Produces:
  - `export function photoPins(detail: TrackDetail): PhotoPin[]` mit `type PhotoPin = { ids: string[]; lat: number; lon: number }`.
    - Fotos in einem Abschnitt mit `reason === "rest"` werden je Abschnitt zu einem Pin zusammengefasst. Die Position ist der Mittelpunkt der Punkte dieses Abschnitts aus `detail.line[index]`.
    - Jedes andere Foto mit Ort bekommt einen eigenen Pin. Ein Foto ohne Ort bekommt keinen Pin.
  - `export function photoLabels(detail: TrackDetail): Map<string, string>` erzeugt „Foto N · HH:MM“, wobei N der zeitlichen Reihenfolge folgt.
  - `MapView.setPhotoPins(pins: PhotoPin[]): void` nutzt eine GeoJSON-Quelle `photo-pins` mit:
    - `cluster: true`
    - `clusterRadius: 36` (Pixel; über diesen Wert hängt das Zusammenfassen vom Zoom ab)
    - `clusterMaxZoom: 18`
    - `clusterProperties: { count: ["+", ["get", "count"]] }`
    - Jedes Feature trägt `count = ids.length` und `ids = ids.join(",")`. Die Ebene zeigt einen Kreis und, wenn `count > 1`, die Zahl.
  - `MapView.onPhotoPins(handlers: { open(id: string): void; hover(ids: string[], at: { x: number; y: number }): void; leave(): void }): void`
    - Die IDs eines Clusters holt sie über `getClusterLeaves(cluster_id, Infinity)` und fasst sie flach zusammen.
    - Klick auf einen Pin mit einem Foto ruft `open` auf, bei mehreren Fotos `hover`. Die Maus über mehreren Fotos ruft ebenfalls `hover` auf.
    - Klicks wirken nur, solange die Ebene sichtbar ist.
  - `MapView.photoPinCount(): number` gibt die gezeichneten Pins für die Tests zurück.
  - **Hover-Fenster `#photo-hover`:** Vorschaubilder (`mediaUrl(id, true)`, `loading="lazy"`) mit Bezeichnung darunter. Ein Klick öffnet das Foto groß. Es schließt beim Verlassen nach 300 ms, außer die Maus ist im Fenster.
  - **Filmstreifen `#filmstrip`** liegt unten über der Karte:
    - Alle Fotos der gewählten Tour nach Zeit, als `<button data-id>` mit Vorschaubild. Das gewählte Foto trägt `.selected`.
    - Am Ende steht `＋`, das ist `open({ multiple: true, filters: images })` und danach `tours.importPaths`.
    - Ohne gewählte Tour ist der Streifen versteckt.
  - **Große Ansicht `#photo-viewer`** schwebt rechts über der Karte, oberhalb des Filmstreifens, mit 46 % Breite:
    - Kopf: Bezeichnung und Datum mit Uhrzeit, `#photo-close`.
    - Bild: `mediaUrl(id)`.
    - Fuß: `#photo-prev`, `#photo-delete`, `#photo-next`. Löschen fragt per `confirm` nach.
    - Details: Originalname und „Pause“ oder Abschnitt.
    - Das Öffnen zentriert die Karte auf das Foto, falls es einen Ort hat (`easeTo`, Zoom bleibt).
  - Die Pfeiltasten links und rechts blättern, solange die Ansicht offen ist. Escape schließt sie.

- [ ] **Step 1: Selbsttest erweitern.** Mit Fixture: 4 Fotos, davon 2 in der Pause.
  ```ts
  report.strip_photos = document.querySelectorAll("#filmstrip button[data-id]").length;   // 4
  report.pins_grouped_rest = photoPins(panel.selected()!).length;                          // 3 (rest = 1 pin)
  clickElement(document.querySelectorAll<HTMLElement>("#filmstrip button[data-id]")[1]);
  report.viewer_open = !el("photo-viewer").hidden;
  report.viewer_label = text("photo-title");                                               // /^Foto 2 · \d\d:\d\d$/
  report.map_visible_beside_viewer = el("photo-viewer").getBoundingClientRect().left > el("map").getBoundingClientRect().left + 100;
  clickElement(el("photo-next")); report.next_label = text("photo-title");                 // "Foto 3 · …"
  // hover over the rest pin: real mousemove at its screen point
  await hoverMapAt(restPin);  report.hover_thumbs = document.querySelectorAll("#photo-hover img").length;   // 2
  view.map.zoomTo(9, { duration: 0 }); await idle();  report.pins_cluster_when_out = view.photoPinCount();  // 1
  clickElement(el("photo-delete")); /* confirm stubbed true in self-test */ 
  await until("deleted", () => document.querySelectorAll("#filmstrip button[data-id]").length === 3);
  ```
  - Für den Selbsttest gibt `host.confirm` immer `true` zurück. Gesteuert wird das über einen Schalter im Panel, den nur `diagnostics.ts` setzt: `panel.autoConfirm = true`.
  - `hoverMapAt` schickt `mousemove` an `view.map.getCanvas()` am Bildschirmpunkt von `map.project`.
  - `ok` verlangt alle Werte, dazu `layout_problems: []`.
- [ ] **Step 2: Laufen lassen. Er muss fehlschlagen.** Expected: Der Build scheitert an `photoPins`.
- [ ] **Step 3: Umsetzen.**
- [ ] **Step 4: Laufen lassen. Er muss bestehen.**
- [ ] **Step 5: Commit.** `git commit -m "Show tour photos as grouped pins, a filmstrip and a large view beside the map"`

### Task 8: Oberfläche: Notizen, Transkription und Einstellungen

**Files:**
- Create: `apps/base/ui/src/notes.ts` (Klasse `NotesTab`)
- Modify: `apps/base/ui/index.html` (`#tab-notes` und unter Einstellungen die Section `#speech`), `tours.ts`, `map.ts` (Notiz-Pins), `main.ts`, `de.ts`, `style.css`, `README.md`
- Test: `diagnostics.ts` (`toursSelfTest` erweitern)

**Interfaces:**
- Consumes: `api.noteAdd`, `mediaSetText`, `mediaDelete`, `mediaDeleteAudio`, `mediaTranscribe`, `whisperStatus`, `whisperDownloadModel`, `whisperCancel`, Event `whisper-progress`
- Produces:
  - `#note-list`: Sprach- und Textnotizen der Tour nach Zeit, als `<li data-id>`. Davor steht ein Symbol, das ein Inline-SVG ist (Mikrofon oder Stift, nach Lucide), kein Emoji. Dazu Uhrzeit und Textanfang (60 Zeichen). Eine Sprachnotiz ohne Text zeigt „(noch nicht transkribiert)“.
  - **Auswahl** öffnet `#note-editor`:
    - `<textarea id="note-text">`, gespeichert bei `change` und beim Verlassen über `mediaSetText`.
    - Für Sprachnotizen kommt dazu `<audio controls src=mediaUrl(id)>`, das ist da, solange es eine Datei gibt.
    - `#note-transcribe` ist ausgegraut ohne Datei, ohne Programm oder ohne Modell. Der Tooltip erklärt den Grund.
    - `#note-delete-audio` erscheint nur bei Sprachnotizen mit Text und Datei und fragt nach.
    - `#note-delete` fragt nach.
  - `#note-new` legt eine Textnotiz an. Sie gehört zum Abschnitt, der im Reiter Abschnitte gewählt ist, sonst zur ganzen Tour. Der Text ist zunächst `t("notes.new_text")`, und der Editor ist offen.
  - `MapView.setNotePins(points: { id: string; lat: number; lon: number }[]): void`: kleine graue Kreise ohne Clustering. Ein Klick wählt die Notiz in der Liste.
  - **Einstellungen**, Section `#speech` mit der Überschrift „Spracherkennung“:
    - Status, also ob das Programm gefunden wurde (mit Pfad) und ob das Modell da ist (mit Größe).
    - `#whisper-download` mit Fortschritt und `#whisper-cancel`.
    - Ein Auswahlfeld für die Sprache (`de` | `auto`).
    - Fehlt `whisper-cli`, steht dort eine Anleitung in zwei Zeilen: „whisper.cpp mit CUDA bauen und `whisper-cli` in den PATH legen, Anleitung im README“.
  - **README:** Abschnitt „Touren“ (Import, Fotos, Notizen, Transkription) mit Bauanleitung für whisper.cpp:
    ```
    git clone https://github.com/ggml-org/whisper.cpp && cd whisper.cpp
    cmake -B build -DGGML_CUDA=1 && cmake --build build -j --config Release
    ```
    Danach `build/bin/whisper-cli` in den PATH legen oder `OUTDOOR_WHISPER` setzen. In der Tabelle der Umgebungsvariablen kommen Zeilen für `OUTDOOR_SELFTEST_TOURS`, `OUTDOOR_WHISPER` und `OUTDOOR_WHISPER_MODEL_URL` dazu.

- [ ] **Step 1: Selbsttest erweitern.** Er läuft mit `OUTDOOR_WHISPER=apps/base/src-tauri/tests/fixtures/fake-whisper.sh`, die Modelldatei legt `$T` vorher als leere Datei an:
  ```ts
  clickElement(el("tab-notes-button"));
  report.notes_listed = document.querySelectorAll("#note-list li[data-id]").length;          // 2
  clickElement(voiceNote()); report.transcribe_enabled = !(el("note-transcribe") as HTMLButtonElement).disabled;
  clickElement(el("note-transcribe"));
  await until("transcribed", () => (el("note-text") as HTMLTextAreaElement).value === "Abzweig zur Hütte ist zu.");
  clickElement(el("note-delete-audio"));
  await until("audio gone", () => el("note-editor").querySelector("audio") === null);
  report.transcribe_disabled_without_audio = (el("note-transcribe") as HTMLButtonElement).disabled;
  clickElement(el("note-new"));
  await until("new note", () => document.querySelectorAll("#note-list li[data-id]").length === 3);
  (el("note-text") as HTMLTextAreaElement).value = "Wasser an der Hütte"; el("note-text").dispatchEvent(new Event("change"));
  await panel.select(panel.selected()!.record.id);             // reload from the core
  report.note_saved = text("note-list").includes("Wasser an der Hütte");
  await openView("settings"); report.speech_status = text("speech-status");                  // mentions the program path
  ```
  - `ok` verlangt alle Werte, dazu `layout_problems: []` in Touren und Einstellungen.
  - Ein zweiter Lauf mit `OUTDOOR_WHISPER=/nonexistent` prüft nur, dass `note-transcribe` ausgegraut ist und `speech-status` „nicht gefunden“ enthält. Der Lauf wird über die Umgebung gesteuert, mit Schlüssel `report.whisper_missing_case`.
- [ ] **Step 2: Laufen lassen. Er muss fehlschlagen.** Expected: Der Build scheitert an `NotesTab`.
- [ ] **Step 3: Umsetzen** mit den Texten in `de.ts`:
  - `"notes.untranscribed": "(noch nicht transkribiert)"`
  - `"notes.new"`, `"notes.new_text": "Neue Notiz"`
  - `"notes.transcribe": "Transkribieren"`
  - `"notes.delete_audio": "Audio löschen"`
  - `"notes.delete_audio.confirm": "Die Aufnahme löschen? Der Text bleibt."`
  - `"speech.title": "Spracherkennung"`
  - `"speech.missing": "whisper-cli nicht gefunden"`
  - `"speech.download": "Sprachmodell laden (1,6 GB)"`
  - `"speech.language"`
  - `"error.whisper_missing"`, `"error.whisper_model_missing"`, `"error.media_no_audio"`, `"error.transcribe_failed"`
  - `about.software` bekommt „kamadak-exif (BSD-2-Clause), whisper.cpp (MIT, separat installiert)“.
- [ ] **Step 4: Laufen lassen. Es muss bestehen.**
  - Beide Läufe des Touren-Tests.
  - Alle Selbsttests aus Meilenstein 1: Shell, Aufzeichnung, Regionen, Teilen mit Port 18765, Suche, Route, Bauen.
  - `cargo test --workspace`, `cargo clippy --workspace`, `pnpm typecheck`.
  - Expected: alles grün. Bekannte Ausnahme ist `failure_carries_the_tail_of_the_output`, der zufällig fehlschlägt.
- [ ] **Step 5: Commit.** `git commit -m "Edit and transcribe tour notes, set up speech recognition in Settings"`

**Meilenstein-Ende:** Anhalten. Der Nutzer prüft von Hand mit einer echten Tour aus Trail. Für die Transkription muss vorher whisper.cpp gebaut sein, die Anleitung steht im README.
