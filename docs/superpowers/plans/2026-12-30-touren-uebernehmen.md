# Alte Touren übernehmen Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Hundreds of GPX files can be imported at once and never twice, and a tour shows the photos of the photo folders that were taken on it.

**Architecture:** The id of a tour from a GPX file with times is a UUID v5 of its points, so the presence check that packages already use finds it again; no schema change. Which folder photos belong to a tour is computed when it is opened, from `library::find::All` (in memory already) and the path of the tour. The page merges them into `PhotoStrip` as entries that cannot be deleted or sent.

**Tech Stack:** Rust 2024 (core-app, `apps/base/src-tauri`), TypeScript (`apps/base/ui`), existing crates only.

**Spec:** `docs/superpowers/specs/2026-12-30-touren-uebernehmen-design.md`

## Global Constraints

- No schema change in either database, no new dependency.
- Folder photos are read only: nothing is copied, synced, or changed in the folders.
- An import never changes a tour that is there.
- Place known: at most 1000 m from the line of the tour and at most 90 minutes before its begin or after its end. Place unknown: at most 15 minutes. Photos of which only the day is known never belong to a tour.
- No log and no error names a name, a place, a time or a path.
- Code and comments English, UI German without "du", texts in `ui/src/i18n/de.ts`. Files up to about 400 lines: `tours.ts`, `photos.ts` and `commands.rs` are larger already, so new logic goes into files of its own.
- The repository is public: test data is made up (Emma, Oma, "Seeweg"), never real tours, names or places of the user.
- `zerogrid-server` in the root and `spikes/` are never added; files are added by name.
- Release builds go to `CARGO_TARGET_DIR=/mnt/data_ssd/Coding/zerogrid/touren-target`: the user's own Base runs from `target/release` and must neither be replaced nor stopped.
- Never open the user's live data folder; self-tests run with `OUTDOOR_DATA_DIR` and `OUTDOOR_DATA` in a throwaway folder.
- Commits end with `Co-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>`.

## Review Focus

1. The same file twice in one import, or two files with the same recording under different names: one tour, the other counted as known.
2. A tour that was renamed, given another sport or cut into sections in Base, then its file imported again: it stays exactly as it is.
3. The folder is on a disk that is not connected: the large view says "Datei fehlt", tiles keep the small picture Base has, nothing hangs, the tour opens at once.
4. The user opens another tour, or another account, while the folder photos are on their way: they never show in the wrong tour.
5. "Löschen", `Entf` or "Senden" on a folder photo: impossible, also right after paging there from a photo of the tour.

---

### Task 1: The same recording is known again

**Files:**
- Create: `crates/core-app/src/gpx_import.rs` (with its tests)
- Modify: `crates/core-app/src/lib.rs` (module, exports), `crates/core-app/src/app.rs:1192` (only what both share moves out)

**Interfaces:**
- Consumes: `parse_gpx`, `Storage::track_presence`, `Storage::import_track_with_ids`, `Storage::purge_track`, `Storage::delete_transfer_declined`, `ImportMode`.
- Produces:

```rust
/// What came of one GPX file.
#[derive(Debug, Serialize)]
pub struct GpxImport {
    pub imported: Vec<TrackRecord>,
    /// Recordings that were there already; nothing was changed.
    pub known: Vec<Uuid>,
    /// Recordings whose tour was deleted here; only with `ImportMode::Default`.
    pub deleted: usize,
}
impl App {
    pub fn take_gpx(&self, xml: &str, activity: Option<Activity>, mode: ImportMode) -> Result<GpxImport, AppError>;
}
/// `None` unless every point has a time and there are at least two.
pub fn recording_id(track: &Track) -> Option<Uuid>;
```

`import_gpx` keeps its signature and its random ids: tests and other callers rely on two tours from one text.

- [ ] **Step 1: Write the failing tests** in `gpx_import.rs`:
  - `the_same_recording_has_the_same_id`: equal for another `name`, `activity`, `ele` and another split into segments; different if one time differs by 1 ms or one latitude by 1e-6.
  - `a_recording_without_times_has_none`: one point without a time gives `None`; one single point gives `None`.
  - `a_file_is_taken_once`: first `imported.len() == 1`; second `imported.is_empty()`, `known == [id]`, and the tour, after `rename` and a change of sport, is unchanged (`TrackRecord` equal before and after).
  - `one_file_with_the_same_track_twice_gives_one_tour`.
  - `a_deleted_tour_comes_back_only_if_wanted`: after `delete_track`, `Default` gives `deleted == 1` and nothing stored; `Recreate` gives the same id again, live.
  - `a_change_on_another_device_wins`: a device that has not fetched the tour yet imports the same text; after a round of sync on both, the other name, the other sport and a deletion made on the first device hold on both.
  - `without_times_each_import_is_a_tour`: two imports, two tours, `known` empty.
  - `another_account_gets_an_id_of_its_own`: account A has the tour, account B imports the same text: `imported.len() == 1`, another id, the tour of A untouched; B imports it again: `known`, nothing new; B deletes it and imports again: `deleted == 1`.
  - `two_devices_make_the_same_tour`: two apps with the same account import the same text: the ids of the tour and of its sections are equal.
  - `a_file_without_sport_stores_nothing`: `AppError::ActivityRequired` with two tracks of which only the first has a type; no tour is stored.
- [ ] **Step 2: Run** `cargo test -p core-app gpx_import` — expected: does not compile, `take_gpx` missing.
- [ ] **Step 3: Implement.** `recording_id`: `Uuid::new_v5(&RECORDING_NAMESPACE, bytes)` with a fixed random namespace; bytes are, for each point of all segments in order, `time_ms` as `i64` LE, then latitude and longitude times 1e7, rounded, as `i32` LE. Checks (sport, flight) for all tracks come before anything is stored. Under `Scope::Owner` the id of the tour is `Uuid::new_v5(&recording_id, owner.as_bytes())`, else `recording_id`; a tour of this scope under either id is known (or deleted). A new tour is stored with the time of its last point (at most now) as its time of creation and change, so that a change or deletion of the same tour on another device wins; with `Recreate` it is now. The ids of the sections are `Uuid::new_v5(&tour_id, &(index as u32).to_le_bytes())`. `Recreate` follows `import_tour_in` for a deleted tour. `changed_locally()` only if something was imported.
- [ ] **Step 4: Run** `cargo test -p core-app` and `cargo clippy -p core-app --all-targets` — expected: all pass, no warning.
- [ ] **Step 5: Commit** "Know a recording again when its GPX file comes twice".

### Task 2: Many files at once

**Files:**
- Create: `apps/base/ui/src/tour-import-gpx.ts`, `apps/base/ui/tests/tour-import-gpx.test.mjs`
- Modify: `apps/base/src-tauri/src/commands.rs:395`, `apps/base/ui/src/api.ts` (`trackImportGpx`), `apps/base/ui/src/tours.ts:1375-1501`, `apps/base/ui/src/i18n/de.ts`

**Interfaces:**
- Consumes: `App::take_gpx`, `GpxImport`.
- Produces: command `track_import_gpx(path, activity: Option<Activity>, mode: ImportMode) -> GpxImport`; in the page

```ts
export interface GpxCounts { imported: number; known: number; deleted: string[] /* paths */ }
/** "Importiert 120 von 429 …"; null below 10 files or if the last one was told less than 250 ms ago. */
export class ImportProgress { constructor(all: number, now?: () => number); step(done: number): string | null }
export function gpxLines(counts: GpxCounts, restored: number): string[];
```

Texts: `tracks.imported.one` „1 Tour importiert“, `tracks.imported.many` „{count} Touren importiert“, `tracks.known.one` „1 war schon da“, `tracks.known.many` „{count} waren schon da“, `tracks.importing` „Importiert {n} von {all} …“, `tracks.deleted.confirm.one` „Diese Tour wurde in Base gelöscht. Wieder anlegen?“, `tracks.deleted.confirm.many` „{count} dieser Touren wurden in Base gelöscht. Wieder anlegen?“. Existing keys with the same meaning are replaced, not doubled.

Self-tests that import one GPX file several times to get several tours (`diagnostics.ts` around 4252, 5002, 5054, 5412 and 6076, `flight-selftest.ts`, `flightmap-selftest.ts`, `stats-selftest.ts`) now find the known tour. Those that need another tour get a file with other times; what they check stays the same.

- [ ] **Step 1: Write the failing tests**: `progress_only_for_ten_files_or_more` (9 → always null; 429 → „Importiert 1 von 429 …“, then null within 250 ms), `the_last_line_names_imported_and_known` (`{imported: 429, known: 3}` → `["429 Touren importiert", "3 waren schon da"]`; `{imported: 0, known: 1}` → `["1 war schon da"]`), `restored_ones_count_as_imported`.
- [ ] **Step 2: Run** `node --test apps/base/ui/tests/tour-import-gpx.test.mjs` — expected: module not found.
- [ ] **Step 3: Implement** both sides. `importNow` collects the paths whose answer has `deleted > 0`, asks once after all files, and runs those again with `recreate`; "no" lists them as skipped. The progress goes to `host.showMessage`. If nothing new came but one was known, that tour is selected. The list is refreshed once at the end, not for each file.
- [ ] **Step 4: Run** `node --test apps/base/ui/tests/*.test.mjs`, `npx tsc --noEmit` in `apps/base/ui`, `cargo test -p zerogrid-base` — expected: all pass.
- [ ] **Step 5: Run** the self-tests `OUTDOOR_SELFTEST_TOURS`, `_FLIGHTS`, `_STATS`, `_FLIGHTMAP` as in `docs/ENTWICKELN.md` — expected: `"ok":true` for each.
- [ ] **Step 6: Commit** "Import many GPX files with progress and none twice".

### Task 3: Which photos were taken on a tour

**Files:**
- Create: `crates/core-app/src/tour_path.rs`, `apps/base/src-tauri/src/library/on_tour.rs`, `apps/base/src-tauri/src/library/on_tour/tests.rs`
- Modify: `crates/core-app/src/lib.rs`, `apps/base/src-tauri/src/library/find.rs` (`Photo` gets `day_only: bool`, `place: Option<[f64; 2]>`), `apps/base/src-tauri/src/library/commands.rs`, `apps/base/src-tauri/src/main.rs` (command)

**Interfaces:**
- Consumes: `position_at`, `section_for_time`, `section_ranges`, `library::find::{All, Photo, zone}`.
- Produces:

```rust
// core-app
pub struct TourPath { /* the loaded track and its sections */ }
impl App { pub fn tour_path(&self, id: Uuid) -> Result<TourPath, AppError>; }
impl TourPath {
    /// First and last time; `None` without times or if the points are not on this computer yet.
    pub fn span(&self) -> Option<(i64, i64)>;
    pub fn position_at(&self, time_ms: i64) -> Option<(f64, f64)>;
    /// Index of the section; a time before the begin gives the first one.
    pub fn section_at(&self, time_ms: i64) -> Option<usize>;
    /// Whether some part of the line, not only a point, is within `metres`.
    pub fn is_near(&self, lat: f64, lon: f64, metres: f64) -> bool;
}
// zerogrid-base, command `library_on_tour(track: Uuid) -> Vec<FolderPhoto>`, by time
#[derive(Serialize)]
pub struct FolderPhoto { pub id: Uuid, pub time_ms: i64, pub lat: Option<f64>, pub lon: Option<f64>, pub section: Option<usize> }
```

- [ ] **Step 1: Write the failing tests**:
  - `tour_path`: `a_place_beside_a_long_straight_line_is_near` (two points 5 km apart, place 900 m beside the middle: near; 1100 m: not), `gaps_between_sections_are_no_line`, `points_not_fetched_yet_have_no_span`.
  - `on_tour`, tour 10:00–12:00 local, zone Europe/Berlin: unplaced photo at 9:45:00 yes, 9:44:59 no, 12:15:00 yes, 12:15:01 no; placed 500 m beside at 8:30 yes, 8:29 no, 13:30 yes; placed 1.5 km beside at 11:00 no; `day_only` at 0:00 of the day of a tour that begins at 0:05 no; content that is also a photo of any tour no; a photo between two tours 20 minutes apart is in both; summer and winter time (tour of 2023-07-14 and of 2023-01-14); the unplaced one has the interpolated place, before the begin the first point; order by time, then id.
  - `an_account_sees_only_its_own` and `without_a_library_there_are_none` (empty list, no error).
  - `forty_thousand_photos_and_a_long_tour_take_a_moment`: 40,000 photos, 12,000 points, below 200 ms in a release build (`#[ignore]`, like `offers/tests/speed.rs`).
- [ ] **Step 2: Run** `cargo test -p core-app tour_path` and `cargo test -p zerogrid-base on_tour` — expected: do not compile.
- [ ] **Step 3: Implement.** First by time (the photos of `All` are sorted by local time), then `is_near` only for those left. The span of the tour goes into local time with `local_of`; the time of a photo back into UTC with the zone (an hour that is there twice: the earlier). The account is asked again at the end, as `Calendars::candidates` does.
- [ ] **Step 4: Run** both crates' tests, the ignored one with `--release`, clippy — expected: all pass.
- [ ] **Step 5: Commit** "Find the folder photos that were taken on a tour".

### Task 4: They are shown in the tour

**Files:**
- Create: `apps/base/ui/src/tour-photos.ts`, `apps/base/ui/tests/tour-photos.test.mjs`
- Modify: `apps/base/ui/src/photos.ts`, `apps/base/ui/src/photo-labels.ts`, `apps/base/ui/src/main.ts` (events), `apps/base/ui/src/api.ts`, `apps/base/ui/src/i18n/de.ts`, `apps/base/ui/src/style.css`, `apps/base/ui/src/icons.ts`

**Interfaces:**
- Consumes: `library_on_tour`, `libraryUrl`, `mediaUrl`, `PhotoPeople.of(hit)`.
- Produces:

```ts
/** A photo as a tour shows it: its own, or one of a photo folder taken on it. */
export interface TourPhoto {
  id: string; folder: boolean; time_ms: number | null; lat: number | null; lon: number | null;
  section: number | null; file_state: FileState; name: string | null;
}
export function tourPhotos(detail: TrackDetail, folder: readonly FolderPhoto[]): TourPhoto[]; // by time, untimed own ones last
export class FolderPhotos { constructor(ask: (track: string) => Promise<FolderPhoto[]>, changed: () => void);
  of(track: string | null): void; again(): void; reset(): void; readonly now: readonly FolderPhoto[] }
```

Texts: `photos.folder` „Aus einem Fotoordner“, `photos.folder.missing` „Datei fehlt“.

- [ ] **Step 1: Write the failing tests**: `own_and_folder_photos_stand_by_time`; `labels_count_both` („Foto 2 · 11:05“ for a folder photo between two own ones); `an_answer_for_another_tour_is_dropped` (ask A, then B, A answers last: `now` is of B); `again_keeps_the_shown_ones_until_the_answer`; `a_failed_question_shows_none_and_says_nothing`; `reset_drops_what_is_on_its_way`; `pins_of_folder_photos_stand_where_they_were_taken`.
- [ ] **Step 2: Run** `node --test apps/base/ui/tests/tour-photos.test.mjs` — expected: module not found.
- [ ] **Step 3: Implement.** `PhotoStrip` works on `TourPhoto` throughout; `photoLabels(detail)` stays for its other callers (notes, sending), which know only own photos. In large: `photo-delete` and `photo-send` hidden for `folder`, and `deleteCurrent` returns at once for one. A picture that fails to load becomes the placeholder „Datei fehlt“, in tiles, hover window and large view. The tile has the mark of a folder with `photos.folder` as its title. `photo-labels.ts` asks `library.photo` for the label of a folder photo and offers no change of it; `PhotoPeople` gets `{ id, tour: false }`. The search of the tab keeps folder photos found by `library.find` with the same words. `library:reading` when a folder is done, and `faces:run` when it is over, call `again()`; a change of account calls `reset()`.
- [ ] **Step 4: Run** all page tests, `npx tsc --noEmit`, `npx vite build` — expected: all pass.
- [ ] **Step 5: Commit** "Show the folder photos of a tour".

### Task 5: Self-test and docs

**Files:**
- Create: `apps/base/src-tauri/src/tour_photos_selftest.rs`, `apps/base/ui/src/tour-photos-selftest.ts`
- Modify: `apps/base/src-tauri/src/main.rs`, `apps/base/ui/src/diagnostics.ts`, `docs/BASE.md` (Import, Fotos, Fotoordner), `docs/ENTWICKELN.md` (the row of the self-test)

**Interfaces:**
- Consumes: everything above; the drawn photos of `library_selftest.rs`.
- Produces: `OUTDOOR_SELFTEST_TOUR_PHOTOS=1`, answers `{"ok":true,…}` like the others.

- [ ] **Step 1: Write the self-test** with real mouse events. Setup: 12 GPX files of made-up tours (two with the same recording), a photo folder with drawn photos during a tour, beside it, at home at the same time (place 30 km away) and with only a day. Keys: `many_files_once` (11 tours, 1 known, progress seen), `second_import_changes_nothing`, `deleted_asked_once`, `folder_photos_by_time`, `none_from_home`, `large_without_delete_and_send`, `paged_from_own_to_folder`, `pin_opens_it`, `other_tour_shows_its_own`, `folder_away_says_missing` (in large; the tiles keep their small pictures), `folders_unchanged`.
- [ ] **Step 2: Run it** in a throwaway folder, then `OUTDOOR_SELFTEST_PHOTOS`, `_LIBRARY`, `_PEOPLE`, `_TOURS`, `_SHELL`, `_CALENDAR` — expected: `"ok":true` for each.
- [ ] **Step 3: Write the docs**, German, in the tone of the chapters around them, with the rules of the spec (1 km, 90 and 15 minutes) and the sentence that nothing is copied.
- [ ] **Step 4: Run** `cargo test --workspace` without Sky as in CI, clippy, fmt, page tests — expected: all pass.
- [ ] **Step 5: Commit** "Test and describe the photos of a tour".

### Task 6: Trial with the real files (controller, no subagent)

- [ ] **Step 1:** Write the preparation script outside the repo, after the rules of the spec; run it into `~/Komoot/fuer-base`. Check: 428 files, the sum of all distances differs from the downloaded ones only by what was left out, every file has a `<type>` that Base knows, the downloaded files are unchanged (checksums before and after).
- [ ] **Step 2:** Release build. Import all into an empty throwaway Base with a throwaway account on a local test server: duration, 428 tours, second import 0 new, sums per year against the list, statistics and records plausible, size and duration of the sync, memory.
- [ ] **Step 3:** Final review of the branch, fix wave, self-tests on the release build.
- [ ] **Step 4: Halt.** Check list for the user: back up the data folder (commands with real paths), import, look at bike trips with their photos, second import, sync to Trail. Then ask for push, PR and merge.
