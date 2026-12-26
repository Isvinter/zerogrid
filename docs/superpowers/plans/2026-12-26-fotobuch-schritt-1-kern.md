# Fotobuch, Schritt 1: Kern ohne Modell – Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Ein Programm für die Kommandozeile macht aus Touren oder einem Fotoordner ein fertiges Buch im Stil „Tourenbuch“ als PDF, noch ohne Sprachmodell.

**Architecture:** Der neue Baustein `core-book` läuft in vier Stufen, jede für sich prüfbar: Quelle → Auswahl → Buch (Daten) → Satz (Typst). Das Umwandeln von Fotos steckt heute in Base und zieht dafür in einen eigenen kleinen Baustein `picture-tools` um. `tools/book-cli` verbindet beides; Base folgt in Schritt 3.

**Tech Stack:** Rust 2024, Typst 0.15 (`typst`, `typst-pdf`, `typst-render`), `image` 0.25 (nur JPEG), `moxcms` (Farbprofile), `kamadak-exif`, ffmpeg/ffprobe (schon Voraussetzung von Base).

**Spec:** `docs/superpowers/specs/2026-12-26-fotobuch-design.md`, Abschnitte „Aussehen: Tourenbuch“, „Aufbau“, „Fotos auswählen“, „Texte“ (nur die schlichte Fassung), „Speichern“, „PDF“, „Reihenfolge“ Punkt 1.

## Global Constraints

- Branch `feature/fotobuch`. Nicht pushen ohne Nachfrage. Halt nach Aufgabe 8: Der Nutzer urteilt über zwei PDFs.
- Nicht Teil: Sprachmodell, Oberfläche in Base, Bildband, Kartenbild (nur die Linie), Transkription.
- `core-book` kennt weder Tauri noch SQLite; `core-app` nur hinter dem Feature `tours`. `core-app`, `core-ffi`, `sky-sync` dürfen `core-book` nie einbinden (sie bauen für iOS und Android).
- Originale werden nur gelesen. Das Programm öffnet nie den laufenden Datenordner von Base.
- Seite 297 × 210 mm, Doppelseite 594 × 210 mm, Beschnitt 3 mm (nur „Zum Drucken“), Fotos 150 dpi (Ansehen) bzw. höchstens 300 dpi (Drucken), nie vergrößert, sRGB. Texte mindestens 8 mm vom Rand.
- Fotos je Tag höchstens 4 (kurz), 8 (normal), 15 (viel). Drei bis sechs Fotos je voller Doppelseite.
- Fast gleich: höchstens 120 s Abstand.
- Das Buch ist deutsch: „Samstag, 13. Juli“, „5,2 km“, „940 m Aufstieg“, „07:10 bis 16:40 Uhr“.
- Das Buch druckt nichts, was nicht aus Track, Foto oder Notiz hervorgeht.
- `unsafe`, `unwrap`, `expect`, `panic` sind außerhalb von Tests verboten (Workspace-Lints). `cargo fmt --all --check` und `cargo clippy -p <crate> --all-targets -- -D warnings` sind vor jedem Commit sauber.
- Neue Crates haben `rust-version = "1.92"` (Typst verlangt es); der Workspace bleibt bei 1.90.
- Code und Kommentare Englisch, Doku Deutsch. Keine echten Fotos, Namen, Orte im Repo: Tests erzeugen ihre Bilder selbst. `zerogrid-server` (Wurzel) und `spikes/` nie anfassen; Dateien beim `git add` einzeln nennen. Commits enden mit der `Co-Authored-By`-Zeile des schreibenden Modells.
- Tests, die ffmpeg brauchen, überspringen sich ohne ffmpeg wie die bestehenden in Base (`ffmpeg_available`).

## Review Focus

1. iPhone-Fotos tragen das Farbprofil Display P3 → im Buch stimmen die Farben, das Bild ist sRGB (Aufgabe 3, `a_wide_gamut_photo_becomes_srgb`).
2. Titel, Notiz oder Dateiname enthält `#`, `$`, `"`, `\` oder sehr lange Wörter → steht wörtlich da und sprengt die Seite nicht (Aufgabe 6, `markup_in_texts_is_printed_as_it_is`, `a_long_title_fits`).
3. Ein Ordner ohne jede Aufnahmezeit (Scans) → ein Buch ohne Datum, Uhrzeiten und Zeitleiste, kein Abbruch (Aufgabe 2, `photos_without_any_time_are_one_undated_day`; Aufgabe 6, `an_undated_day_has_no_time_axis`).
4. Eine beschädigte Datei zwischen guten → wird übersprungen und genannt (Aufgabe 3, `a_broken_photo_is_reported_not_fatal`).
5. Track ohne Höhen oder ohne Zeiten → kein Höhenprofil bzw. keine erfundene Dauer statt „0 m“ (Aufgabe 6, `a_track_without_elevation_has_no_profile`; Aufgabe 5, `plain_text_leaves_out_what_is_unknown`).

## Dateien

| Datei | Aufgabe |
|---|---|
| neu `crates/picture-tools/{Cargo.toml,src/lib.rs,src/heif.rs}`; `apps/base/src-tauri/src/{pictures,heif,media}.rs`, `apps/base/src-tauri/Cargo.toml` | Umzug (1) |
| neu `crates/core-book/{Cargo.toml,src/lib.rs,src/source.rs,src/exif.rs,src/folder.rs,src/when.rs}` | Quelle (2) |
| neu `crates/core-book/src/picture.rs` | Bilder (3) |
| neu `crates/core-book/src/select.rs` | Auswahl (4) |
| neu `crates/core-book/src/{book.rs,layout.rs,templates.rs,texts.rs}` | Buch (5) |
| neu `crates/core-book/src/render.rs`, `crates/core-book/src/typst/tourenbuch.typ`, `crates/core-book/fonts/` | Satz (6) |
| neu `crates/core-book/src/tours.rs`, `tools/book-cli/{Cargo.toml,src/main.rs,tests/cli.rs}`; `crates/core-app/src/app.rs`; `docs/KOMMANDOZEILE.md`, `docs/DATENQUELLEN.md` | Touren und Programm (7) |
| – | Probe mit echten Daten (8) |

---

### Task 1: Umwandeln von Fotos als eigener Baustein

**Files:**
- Create: `crates/picture-tools/Cargo.toml`, `crates/picture-tools/src/lib.rs`, `crates/picture-tools/src/heif.rs`
- Modify: `Cargo.toml` (`picture-tools` in `[workspace.dependencies]`), `apps/base/src-tauri/Cargo.toml`, `apps/base/src-tauri/src/pictures.rs`, `apps/base/src-tauri/src/media.rs`, `apps/base/src-tauri/src/main.rs`
- Delete: `apps/base/src-tauri/src/heif.rs` (mit `git mv`)

**Interfaces:**
- Produces (Crate `picture_tools`, Verhalten wie heute in Base):
  - `pub struct Tools<'a> { pub ffmpeg: &'a str, pub ffprobe: &'a str, pub limit: Duration }`, `pub const TOOLS: Tools<'static>`
  - `pub enum Format { Jpeg, Png, Webp, Heif }` mit `Format::of(&Path) -> Option<Format>`, `Format::from_head(&[u8])`
  - `pub enum Failed { Start(String), Stopped(String), Picture(String) }`
  - `pub fn head`, `pub fn brands`, `pub fn read_from`, `pub fn upright(source, format, filter: Option<&'static str>, on_white, tools) -> Result<Command, Failed>`, `pub fn run(&mut Command, Duration) -> Result<Vec<u8>, Failed>`
  - Neu: `upright` nimmt den Filter als `Option<&str>` (Aufgabe 3 baut ihn zur Laufzeit).

Reiner Umzug: kein neues Verhalten. In Base bleiben `prepare`, `measure`, `Work` und alles mit `AppError`. `impl From<Failed> for AppError` ist nach dem Umzug nicht mehr erlaubt (beide Typen fremd); in Base ersetzt ihn `fn tool_error(failed: Failed) -> AppError` in `pictures.rs` mit denselben drei Zuordnungen. Tests ziehen mit dem Code um, den sie prüfen; gemeinsame Testhelfer und Musterdateien (`fixture`, `corners`, `jpeg_size`) ziehen mit, wenn nur der neue Baustein sie braucht, sonst bleiben sie in Base und der Baustein bekommt eigene.

- [ ] **Step 1:** Vorher zählen: `cargo test -p zerogrid-base 2>&1 | grep '^test result'` und die Zahl der Tests notieren.
- [ ] **Step 2:** Code und Tests umziehen, Aufrufe in Base anpassen.
- [ ] **Step 3:** Run: `cargo test -p picture-tools -p zerogrid-base` – Expected: alles grün, die Summe beider Crates ist nicht kleiner als vorher.
- [ ] **Step 4:** Run: `cargo clippy -p picture-tools -p zerogrid-base --all-targets -- -D warnings` – Expected: keine Meldung.
- [ ] **Step 5:** Commit `Move the picture conversion of Base into a crate of its own`

---

### Task 2: Quelle

**Files:**
- Create: `crates/core-book/Cargo.toml`, `src/lib.rs`, `src/source.rs`, `src/when.rs`, `src/exif.rs`, `src/folder.rs`
- Modify: `Cargo.toml`

**Interfaces:**
- Consumes: `core_track::{Track, TrackStats, Activity}`, `core_gpx::parse_gpx`, `picture_tools::Format`
- Produces:

```rust
/// Milliseconds since 1970 as a clock on the spot showed them (UTC plus offset).
pub struct LocalTime(pub i64);
impl LocalTime { pub fn from_utc(ms: i64, offset_min: i32) -> Self; pub fn date(self) -> time::Date; pub fn clock(self) -> String /* "07:10" */ }

pub struct Source { pub title: Option<String>, pub tours: Vec<Tour>, pub photos: Vec<Photo>, pub notes: Vec<Note>, pub problems: Vec<String> }
pub struct Tour { pub id: Uuid, pub name: Option<String>, pub activity: Activity, pub track: Track, pub stats: TrackStats, pub offset_min: i32 }
pub struct Photo { pub id: Uuid, pub file: PathBuf, pub tour: Option<Uuid>, pub taken: Option<LocalTime>, pub place: Option<[f64; 2]> /* lon, lat; kept for the later steps */ }
pub struct Note { pub taken: Option<LocalTime>, pub tour: Option<Uuid>, pub text: String }

// exif.rs
pub struct Taken { pub local: LocalTime, pub offset_min: Option<i32> }
pub fn read_taken(file: &Path) -> Option<Taken>;
pub fn read_place(file: &Path) -> Option<[f64; 2]>;

// folder.rs; `zone` gives the computer's offset in minutes at a UTC time
pub fn from_folder(dir: &Path, zone: &dyn Fn(i64) -> i32) -> Result<Source, BookError>;

// source.rs
pub struct Day { pub date: Option<time::Date>, pub tours: Vec<Uuid>, pub photos: Vec<Photo>, pub notes: Vec<Note> }
pub fn days(source: &Source) -> Vec<Day>;
```

Regeln: `from_folder` liest den Ordner ohne Unterordner: Bilder (jpg, jpeg, png, heic, heif, webp), `*.gpx` als Touren, `*.txt` als je eine Notiz. Beginnt der Name einer Textdatei mit `JJJJ-MM-TT`, gehört die Notiz zu diesem Tag, sonst zum ersten. Titel ist der Name des Ordners. Fotos haben die Uhrzeit, wie sie in der Datei steht. `offset_min` eines Tracks: die Abweichung aus einem Foto desselben Tages, sonst `zone`. Ein Foto ohne Zeit gehört zum ersten Tag seiner Tour, sonst zum ersten Tag der Quelle. `BookError` ist ein `thiserror`-Enum in `lib.rs`: `Folder(String)`, `NoContent`, `Picture(String)`, `Typeset(String)`, `Io(String)`.

- [ ] **Step 1: Tests schreiben** (`src/folder.rs`, `src/exif.rs`, `src/source.rs`; Bilder mit EXIF baut ein Testhelfer aus einem kleinen JPEG und einem `exif::experimental::Writer`):

```rust
#[test] fn the_clock_of_the_camera_counts() {
    // DateTimeOriginal "2013:07:13 07:20:00", no offset
    let taken = read_taken(&photo).unwrap();
    assert_eq!((taken.local.clock().as_str(), taken.offset_min), ("07:20", None));
}
#[test] fn an_offset_in_the_photo_is_kept() { /* OffsetTimeOriginal "+07:00" */ assert_eq!(read_taken(&p).unwrap().offset_min, Some(420)); }
#[test] fn a_photo_without_a_time_has_none() { assert!(read_taken(&p).is_none()); }
#[test] fn a_folder_becomes_days() {
    // photos of 13, 13 and 15 July, a note "2013-07-15 grat.txt"
    let days = days(&source);
    assert_eq!(days.iter().map(|d| d.photos.len()).collect::<Vec<_>>(), [2, 1]);
    assert_eq!(days[1].notes.len(), 1);
}
#[test] fn photos_without_any_time_are_one_undated_day() { assert_eq!(days.len(), 1); assert_eq!(days[0].date, None); }
#[test] fn a_photo_without_a_time_joins_the_first_day() { assert_eq!(days[0].photos.len(), 2); assert!(days[0].photos.iter().any(|p| p.taken.is_none())); }
#[test] fn a_gpx_file_becomes_a_tour_in_the_zone_of_the_photos() { assert_eq!(source.tours[0].offset_min, 420); }
#[test] fn a_broken_gpx_file_is_a_problem_not_an_error() { assert_eq!(source.problems.len(), 1); assert_eq!(source.photos.len(), 1); }
#[test] fn an_empty_folder_has_no_content() { assert!(matches!(from_folder(&dir, &zone), Err(BookError::NoContent))); }
#[test] fn a_tour_over_midnight_is_on_both_days() { assert_eq!(days.len(), 2); assert!(days.iter().all(|d| d.tours == [tour])); }
```

- [ ] **Step 2:** Run: `cargo test -p core-book` – Expected: FAIL (nicht vorhanden).
- [ ] **Step 3:** Umsetzen.
- [ ] **Step 4:** Run: `cargo test -p core-book` – Expected: PASS.
- [ ] **Step 5:** Commit `Read tracks, photos and notes of a folder as the source of a book`

---

### Task 3: Bilder lesen, messen, zuschneiden

**Files:**
- Create: `crates/core-book/src/picture.rs`

**Interfaces:**
- Consumes: `picture_tools::{Format, TOOLS, upright, run}`, `Photo`
- Produces:

```rust
pub struct Measured { pub width: u32, pub height: u32, pub sharpness: f32, pub exposure: f32 /* 0 bad .. 1 good */, pub print: u64 /* dHash, 9x8 grey */ }
impl Measured { pub fn portrait(&self) -> bool; pub fn alike(&self, other: &Measured) -> bool /* at most 10 bits differ */ }

/// Upright sRGB copy, longer side at most 3600 px, never enlarged, without metadata.
pub fn copy_for_book(source: &Path, target: &Path) -> Result<Measured, BookError>;
/// All of them on up to 4 threads; those that fail are named in the second list by file name.
pub fn copy_all(photos: &[Photo], dir: &Path, progress: &(dyn Fn(usize, usize) + Sync)) -> (HashMap<Uuid, Measured>, Vec<String>);

pub struct Crop { pub x: f32, pub y: f32 } // centre of the visible part, 0..1; default 0.5/0.5
/// The part of a book copy that a place of `w_mm` x `h_mm` shows, as JPEG quality 90; `dpi` is an upper limit.
pub fn cut(copy: &Path, w_mm: f32, h_mm: f32, crop: Crop, dpi: f32) -> Result<Vec<u8>, BookError>;
/// The resolution a place really gets.
pub fn dpi_of(measured: &Measured, w_mm: f32, h_mm: f32) -> f32;
```

Weg: ffmpeg macht aus jedem Format ein aufrechtes JPEG und behält dabei das Farbprofil (mit einem HEIC in Display P3 nachgesehen). Danach liest `image` es, `moxcms` rechnet nach sRGB um, wenn ein anderes Profil darin steckt. Kopien liegen als `<id>.jpg` in `dir`. Schärfe: Varianz des Laplace-Filters auf Grau bei 512 px langer Seite. Belichtung: 1 minus Anteil der Pixel unter 5 oder über 250.

- [ ] **Step 1: Tests schreiben:**

```rust
#[test] fn a_wide_gamut_photo_becomes_srgb() {
    // JPEG filled with (200, 60, 60), Display P3 profile from moxcms embedded
    // expected value computed with moxcms from the same profile, tolerance 3 per channel
    assert!(close(pixel(&copy), expected, 3)); assert_ne!(expected, [200, 60, 60]); assert!(no_profile_but_srgb(&copy));
}
#[test] fn a_turned_photo_is_upright() { /* 40x20, orientation 6 */ assert_eq!((m.width, m.height), (20, 40)); assert!(m.portrait()); }
#[test] fn a_large_photo_is_made_smaller_a_small_one_stays() { assert_eq!(big.width, 3600); assert_eq!(small.width, 400); }
#[test] fn the_copy_has_no_place() { /* EXIF with GPS */ assert!(exif_of(&copy).is_none()); }
#[test] fn a_blurred_photo_is_less_sharp() { assert!(sharp.sharpness > 4.0 * blurred.sharpness); }
#[test] fn the_same_view_twice_is_alike_another_is_not() { assert!(a.alike(&a_brighter)); assert!(!a.alike(&b)); }
#[test] fn a_cut_has_the_shape_of_its_place() { /* 4000x3000 into 100x100 mm at 150 dpi */ assert_eq!(size(&cut), (591, 591)); }
#[test] fn a_cut_is_never_enlarged() { /* 400x300 into 100x75 mm at 300 dpi */ assert_eq!(size(&cut), (400, 300)); }
#[test] fn the_crop_stays_inside_the_photo() { /* Crop {x: 1.0, y: 0.0} */ assert_eq!(size(&cut), (591, 591)); }
#[test] fn a_broken_photo_is_reported_not_fatal() { let (ok, bad) = copy_all(..); assert_eq!((ok.len(), bad.len()), (2, 1)); }
```

- [ ] **Step 2:** Run: `cargo test -p core-book picture` – Expected: FAIL.
- [ ] **Step 3:** Umsetzen.
- [ ] **Step 4:** Run: `cargo test -p core-book picture` – Expected: PASS.
- [ ] **Step 5:** Commit `Prepare photos for a book in sRGB and measure them`

---

### Task 4: Fotos auswählen

**Files:**
- Create: `crates/core-book/src/select.rs`

**Interfaces:**
- Consumes: `Day`, `Photo`, `Measured`
- Produces:

```rust
pub enum Amount { Short, Normal, Many }
impl Amount { pub fn per_day(self) -> usize } // 4, 8, 15
/// What a model will say about a photo in step 2; without it `None`.
pub struct Judgement { pub mark: u8 /* 1..=10 */, pub caption: String }
pub struct Rated { pub photo: Photo, pub measured: Measured, pub judgement: Option<Judgement>, pub score: f32 }
pub struct Picked { pub chosen: Vec<Rated> /* by time */, pub spare: Vec<Rated> }
pub fn pick(photos: Vec<(Photo, Measured, Option<Judgement>)>, amount: Amount) -> Picked;
pub fn cover(days: &[Picked]) -> Option<Uuid>;
```

Verfahren: (1) Nach Zeit ordnen; Fotos im Abstand von höchstens 120 s zum vorigen der Gruppe und `alike` bilden eine Gruppe, das schärfste vertritt sie, die übrigen werden `spare`. Fotos ohne Zeit bilden keine Gruppen. (2) `score` = `0.7 * Rang der Schärfe im Tag (0..1) + 0.3 * exposure`; mit Urteil `mark / 10`. (3) Die Zeit vom ersten bis zum letzten Foto in `per_day` gleich lange Fächer teilen; aus jedem belegten Fach kommt das beste. (4) Bleiben Plätze frei, kommt jeweils das Foto dazu, das am weitesten von allen gewählten entfernt ist, bei Gleichstand das bessere. (5) Titelbild: bestes gewähltes Querformat, sonst bestes überhaupt.

- [ ] **Step 1: Tests schreiben:**

```rust
#[test] fn of_a_burst_the_sharpest_stays() { assert_eq!(ids(&p.chosen), [sharp]); assert_eq!(p.spare.len(), 2); }
#[test] fn the_same_view_an_hour_later_is_another_photo() { assert_eq!(p.chosen.len(), 2); }
#[test] fn the_day_is_covered_evenly() { /* 20 good ones at 8 h, one each at 12 h and 16 h, Short */ assert!(has(&p, noon) && has(&p, afternoon)); assert_eq!(p.chosen.len(), 4); }
#[test] fn few_photos_are_all_taken() { assert_eq!(p.chosen.len(), 3); }
#[test] fn the_amounts_are_kept() { assert_eq!([4, 8, 15], [Short, Normal, Many].map(|a| pick(forty(), a).chosen.len())); }
#[test] fn chosen_photos_are_in_order_of_time() { assert!(sorted(&p.chosen)); }
#[test] fn photos_without_time_are_kept_apart_and_last() { assert_eq!(p.chosen.last().unwrap().photo.taken, None); }
#[test] fn a_mark_counts_more_than_sharpness() { assert_eq!(ids(&p.chosen)[0], blurred_with_mark_9); }
#[test] fn the_cover_is_the_best_landscape() { assert_eq!(cover(&days), Some(best_landscape)); }
#[test] fn without_landscape_the_cover_is_the_best_portrait() { assert_eq!(cover(&days), Some(best_portrait)); }
#[test] fn the_choice_is_the_same_every_time() { assert_eq!(ids(&pick(a, Normal).chosen), ids(&pick(shuffled_a, Normal).chosen)); }
```

- [ ] **Step 2:** Run: `cargo test -p core-book select` – Expected: FAIL.
- [ ] **Step 3:** Umsetzen.
- [ ] **Step 4:** Run: `cargo test -p core-book select` – Expected: PASS.
- [ ] **Step 5:** Commit `Choose the photos of a day for a book`

---

### Task 5: Das Buch als Daten

**Files:**
- Create: `crates/core-book/src/book.rs`, `src/layout.rs`, `src/templates.rs`, `src/texts.rs`

**Interfaces:**
- Consumes: `Source`, `days`, `Picked`, `Measured`, `core_track::compute_section_stats`
- Produces (alles `Serialize + Deserialize`, Datei `book.json`, `version: 1`):

```rust
pub struct Choice<T> { pub suggested: T, pub edited: Option<T> }
impl<T> Choice<T> { pub fn shown(&self) -> &T; pub fn reset(&mut self) }

pub struct Book { pub version: u32, pub id: Uuid, pub style: Style /* Tourenbuch */, pub amount: Amount,
    pub title: Choice<String>, pub period: String, pub cover: Choice<Option<Uuid>>,
    pub photos: BTreeMap<Uuid, BookPhoto>, pub days: Vec<BookDay>, pub routes: Vec<Route>, pub spreads: Vec<Spread> }
pub struct BookPhoto { pub taken: Option<LocalTime>, pub width: u32, pub height: u32, pub score: f32, pub caption: Choice<String>, pub crop: Choice<Crop>, pub left_out: bool }
pub struct BookDay { pub date: Option<Date>, pub heading: String, pub text: Choice<String>, pub quote: Choice<Option<String>>, pub photos: Vec<Uuid>, pub from: Option<LocalTime>, pub to: Option<LocalTime> }
pub struct Route { pub name: String, pub line: Vec<Vec<[f64; 2]>>, pub profile: Vec<[f32; 2]> /* m along, m high; empty: none */, pub rows: Vec<(String, String)>, pub map: Option<String> /* file; step 3 */ }
pub enum Spread { Day { day: usize, template: String, places: Vec<Uuid> }, TwoDays { left: Half, right: Half }, Route { route: usize } }
pub struct Half { pub day: usize, pub template: String, pub places: Vec<Uuid> }

/// `picked[i]` belongs to `days(source)[i]`.
pub fn make(source: &Source, picked: &[Picked], amount: Amount) -> Book;
/// Lays out one spread anew after `left_out` changed; texts, captions and crops stay.
pub fn relayout(book: &mut Book, spread: usize);

// templates.rs, millimetres on the double page
pub struct Rect { pub x: f32, pub y: f32, pub w: f32, pub h: f32 }
pub struct Template { pub name: &'static str, pub places: &'static [Rect], pub quote: Option<Rect> }
pub enum Spot { Photo(Uuid), Caption(Uuid), DayText(usize), Quote(usize) }
/// What lies where on a spread, for the setting and later for clicks in Base.
pub fn spots(book: &Book, spread: usize) -> Vec<(Spot, Rect)>;
pub fn full(n: usize) -> impl Iterator<Item = &'static Template>; // n 0..=6
pub fn half(n: usize) -> impl Iterator<Item = &'static Template>; // n 0..=2, left half; the right one is moved by 292 mm

// texts.rs
pub fn heading(date: Option<Date>) -> String;            // "Samstag, 13. Juli"; undated: "Ohne Datum"
pub fn period(first: Date, last: Date) -> String;        // "13. bis 16. Juli 2013"
pub fn plain(tracks: &[&TrackStats], from: Option<LocalTime>, to: Option<LocalTime>) -> String;
pub fn title(source: &Source) -> String;
```

**Musterseiten.** Text oben links: x 20, y 13, Breite 118; darunter höchstens bis y 88. Zeitleiste y 190, x 20–574. Unter jedem Platz bleiben 10 mm für die Unterschrift. Kein Foto läuft über den Falz (x 282–312 frei). Werte x, y, Breite, Höhe:

```text
6a (20,92,100,75) (150,20,132,99) (150,132,48,36) (312,20,100,75) (312,109,78,58) (432,20,110,147)
6b (20,98,92,69) (150,20,110,147) (312,20,196,147) (518,20,56,42) (518,72,56,42) (518,125,56,42)
5a (20,98,92,69) (150,20,132,99) (312,20,120,90) (312,124,58,43) (452,20,96,128)
5b (20,98,92,69) (150,20,132,99) (312,20,126,94) (312,127,56,42) (448,20,126,94)
4a (20,98,92,69) (150,20,110,147) (312,20,110,147) (432,20,142,106)    quote (432,140,142,30)
4b (20,98,92,69) (150,20,132,99) (312,20,196,147) (518,20,56,42)       quote (150,134,132,34)
3a (20,98,92,69) (150,20,110,147) (312,20,196,147)                     quote (518,20,56,120)
3b (20,98,92,69) (150,20,132,99) (312,20,196,147)                      quote (150,134,132,34)
2a (150,45,132,99) (312,20,196,147)                                    quote (20,110,118,50)
2b (150,20,110,147) (312,20,110,147)                                   quote (432,20,142,60)
1a (312,20,196,147)                                                    quote (150,60,132,60)
1b (312,20,110,147)                                                    quote (150,60,132,60)
half 2a (20,92,100,75) (150,20,132,99)     half 2b (20,92,100,75) (150,20,110,147)
half 1a (150,20,132,99)                    half 1b (150,20,110,147)            half 0a quote (150,45,132,80)
0a quote (150,60,424,80)
```

**Aufteilung.** Je Tag `ceil(n / 6)` Doppelseiten, die Fotos gleichmäßig und in zeitlicher Folge verteilt; nur die erste trägt Text und Zitat, jede die Zeitleiste. Ein Tag mit höchstens zwei Fotos teilt sich die Doppelseite mit dem nächsten, wenn der auch höchstens zwei hat, auch wenn die beiden zu verschiedenen Touren gehören; dann folgen danach beide Strecken in ihrer Reihenfolge. Zitate kurzer Tage erscheinen auf geteilten Seiten nur bei Tagen ohne Foto. Ein Tag ohne Fotos bekommt keine Doppelseite, außer er hat eine Notiz als Zitat. Nach dem letzten Tag einer Tour folgt ihre Seite „Die Strecke“. Plätze werden in der Reihenfolge der Muster (links nach rechts, oben nach unten) mit den Fotos in zeitlicher Folge gefüllt. Unter den Mustern passender Größe gewinnt das mit den kleinsten Kosten: Summe über alle Plätze von `2 * abgeschnittener Anteil + (Fläche des Platzes / größte Fläche) * (1 - score)`, dazu `0.3`, wenn die vorige Tagesseite dasselbe Muster hat. Bei Gleichstand gewinnt das erste.

**Texte ohne Modell.** `plain`: Teile mit Komma, Unbekanntes fehlt: Strecke mit einer Nachkommastelle, Aufstieg (ab 10 m), Zeitspanne: „5,2 km, 940 m Aufstieg, 07:10 bis 16:40 Uhr“. Ist nichts bekannt, leer. Zahlen eines Tages: die der Tour, wenn sie nur diesen Tag hat, sonst aus den Punkten des Tages neu gerechnet. Unterschrift leer (gedruckt wird nur die Uhrzeit). Zitat: die erste Notiz des Tages mit höchstens 160 Zeichen, wörtlich; sonst keins. Titel: `Source::title`; bei genau einer Tour ihr Name, außer er ist der von selbst vergebene (`JJJJ-MM-TT HH:MM …`), dann „Wandern am 29. November 2026“; bei mehreren „Touren“. Zeilen einer Strecke: Strecke, Aufstieg, Dauer („1:30 Stunden“), Höchster Punkt; was unbekannt ist, fehlt. Sportarten heißen wie in Base (`apps/base/ui/src/i18n/de.ts`).

- [ ] **Step 1: Tests schreiben:**

```rust
#[test] fn no_place_touches_fold_edge_or_axis() { for t in all() { for p in t.places { assert!(p.x >= 20.0 && p.x + p.w <= 574.0 && p.y >= 8.0 && p.y + p.h <= 170.0); assert!(p.x + p.w <= 283.0 || p.x >= 311.0); } } }
#[test] fn no_two_places_overlap() { /* caption room of 10 mm below counts to the place, the quote is a place */ for t in all() { assert_eq!(overlaps(t), 0, "{}", t.name); } }
#[test] fn eight_photos_of_a_day_make_two_spreads_of_four() { assert_eq!(places(&book), [4, 4]); }
#[test] fn a_portrait_gets_an_upright_place() { /* L P L */ assert_eq!(template(&book, 0), "3a"); }
#[test] fn neighbours_do_not_look_the_same() { /* two days, four landscapes each */ assert_ne!(template(&book, 0), template(&book, 1)); }
#[test] fn two_short_days_share_a_spread() { assert!(matches!(book.spreads[0], Spread::TwoDays { .. })); }
#[test] fn a_short_day_between_long_ones_fills_its_spread() { assert!(matches!(book.spreads[1], Spread::Day { .. })); }
#[test] fn a_tour_without_photos_has_only_its_route() { assert!(matches!(book.spreads[..], [Spread::Route { .. }])); }
#[test] fn a_day_with_only_a_note_shows_its_quote() { assert_eq!(template(&book, 0), "0a"); }
#[test] fn short_days_of_two_tours_are_followed_by_both_routes() { assert_eq!(kinds(&book), "TRR"); }
#[test] fn spots_name_photo_caption_and_text() { assert_eq!(spots(&book, 0).len(), 2 * photos + 2); }
#[test] fn the_route_follows_the_last_day_of_its_tour() { /* tour 1: days 1-2, tour 2: day 3 */ assert_eq!(kinds(&book), "DDRDR"); }
#[test] fn plain_text_is_german() { assert_eq!(plain(&[&stats], from, to), "5,2 km, 940 m Aufstieg, 07:10 bis 16:40 Uhr"); }
#[test] fn plain_text_leaves_out_what_is_unknown() { assert_eq!(plain(&[], from, to), "07:10 bis 16:40 Uhr"); assert_eq!(plain(&[], None, None), ""); }
#[test] fn periods() { assert_eq!(period(d(2013,7,13), d(2013,7,16)), "13. bis 16. Juli 2013"); assert_eq!(period(d(2013,7,30), d(2013,8,2)), "30. Juli bis 2. August 2013"); assert_eq!(period(d(2013,12,30), d(2014,1,2)), "30. Dezember 2013 bis 2. Januar 2014"); assert_eq!(period(d(2013,7,13), d(2013,7,13)), "13. Juli 2013"); }
#[test] fn a_quote_is_the_note_word_for_word_or_none() { assert_eq!(quote(&["kurz und gut"]), Some("kurz und gut".into())); assert_eq!(quote(&[&"x".repeat(161)]), None); }
#[test] fn an_own_name_is_the_title_a_given_one_is_not() { assert_eq!(title(&named("Rund um den See")), "Rund um den See"); assert_eq!(title(&named("2026-11-29 13:31 Wandern")), "Wandern am 29. November 2026"); }
#[test] fn edits_survive_a_new_layout() { /* caption and crop edited, another photo left out, relayout, taken back in, relayout */ assert_eq!(book.photos[&id].caption.shown(), "Mein Text"); assert_eq!(book.photos[&id].crop.shown().x, 0.2); assert_eq!(book.days[0].text.shown(), "Eigener Text"); }
#[test] fn a_book_reads_back_as_it_was_written() { assert_eq!(from_str::<Book>(&to_string(&book)?)?, book); }
```

- [ ] **Step 2:** Run: `cargo test -p core-book` – Expected: die neuen FAIL.
- [ ] **Step 3:** Umsetzen. Widersprechen sich ein Musterwert und `no_place_touches_fold_edge_or_axis` oder `no_two_places_overlap`, gilt der Test; den Wert um das Nötige ändern und im Bericht nennen.
- [ ] **Step 4:** Run: `cargo test -p core-book` – Expected: PASS.
- [ ] **Step 5:** Commit `Lay out a tour book as data`

---

### Task 6: Satz mit Typst

**Files:**
- Create: `crates/core-book/src/render.rs`, `crates/core-book/src/typst/tourenbuch.typ`, `crates/core-book/fonts/` (TeX Gyre Schola: regular, bold, italic, mit Lizenztext)
- Modify: `crates/core-book/Cargo.toml`, `Cargo.toml`

**Interfaces:**
- Consumes: `Book`, `spots`, `cut`, `dpi_of`
- Produces:

```rust
pub enum Purpose { Screen, Print } // 150 dpi without bleed; 300 dpi with 3 mm bleed
pub struct Typeset { /* … */ }
pub fn typeset(book: &Book, photos: &Path /* folder of the book copies */, purpose: Purpose) -> Result<Typeset, BookError>;
impl Typeset { pub fn pages(&self) -> usize; pub fn pdf(&self) -> Result<Vec<u8>, BookError>; pub fn png(&self, page: usize, dpi: f32) -> Result<Vec<u8>, BookError> }
/// Photos printed below 150 dpi: name of the day and the resolution.
pub fn too_coarse(book: &Book) -> Vec<(String, u32)>;
```

Eine eigene kleine `typst::World` kennt nur Dateien im Speicher: das Muster, `book.json` mit fertigen Texten und Rechtecken, die zugeschnittenen Bilder und die beiliegenden Schriften. Sie liest nie von der Platte oder aus dem Netz. Alle Texte gehen als Daten in `book.json`, nie als Typst-Quelltext. Jede Doppelseite wird zweimal gesetzt, einmal um 0 und einmal um 297 mm nach links verschoben. Seiten: Einband vorn, Doppelseiten, Einband hinten (nur die Einbandfarbe).

Aussehen (Farben: Blau `#1f4aa8`, Punkt `#c8202b`, Grau `#555555`, Profilfläche `#dfe6f3`; Schrift TeX Gyre Schola):
- Einband: Blau bis in den Beschnitt mit feinen helleren Linien wie Leinen; Foto 140 × 105 mm bei (78,5 | 38), Hochformat 92 × 123 mm bei (102,5 | 24); Titel 13 mm bei y 156, Zeitraum 5 mm bei y 174, beide mittig und weiß. Ohne Foto steht der Titel bei y 90.
- Tag: Überschrift 8,5 mm fett blau; Text 4,5 mm; Unterschrift 3,4 mm: Uhrzeit fett blau, dann Text grau; Zitat 5,4 mm kursiv blau in deutschen Anführungszeichen.
- Zeitleiste: Linie 0,5 mm blau, Punkte 3,4 mm rot, Beschriftung alle zwei Stunden (über zwölf Stunden Spanne alle drei) 3,2 mm grau, von der vollen Stunde vor `from` bis zur vollen Stunde nach `to`. Zwei kurze Tage haben je eine über ihre Hälfte.
- Die Strecke: Linie des Tracks (winkeltreu, Norden oben) in (24 | 24, 250 × 146), Start gefüllt, Ziel offen; rechts Überschrift „Die Strecke“, bei mehreren Touren darunter der Name; Zeilen mit feinen Linien; Höhenprofil in (317 | 120, 257 × 50).
- Passt ein Text nicht in seinen Bereich, wird er in Schritten bis auf 70 % verkleinert, danach mit „…“ gekürzt.

- [ ] **Step 1: Tests schreiben** (`lopdf` als dev-dependency; Musterbuch aus erzeugten Bildern):

```rust
#[test] fn a_book_has_covers_and_two_pages_per_spread() { assert_eq!(t.pages(), 2 + 2 * book.spreads.len()); }
#[test] fn print_has_bleed_screen_has_none() { assert_eq!(media_box(&print), mm(303.0, 216.0)); assert_eq!(trim_box(&print), mm(297.0, 210.0)); assert_eq!(media_box(&screen), mm(297.0, 210.0)); }
#[test] fn markup_in_texts_is_printed_as_it_is() { /* title `#panic() $x$ "a" \ *b*` */ assert!(text(&pdf, 0).contains("#panic() $x$")); }
#[test] fn a_long_title_fits() { /* 200 characters without a space */ assert_eq!(t.pages(), expected); assert!(inside_page(&t, 0)); }
#[test] fn umlauts_and_dashes_have_glyphs() { /* "Größe – „Übergang“ …" */ assert_eq!(missing_glyphs(&t), 0); }
#[test] fn an_undated_day_has_no_time_axis() { assert!(!text(&pdf, 1).contains("Uhr")); }
#[test] fn a_photo_without_a_time_has_no_dot_and_no_clock() { assert_eq!(dots(&t), 2); }
#[test] fn a_track_without_elevation_has_no_profile() { assert!(!text(&pdf, 3).contains("Höhenprofil")); }
#[test] fn the_time_axis_goes_on_over_the_fold() { /* photos at 8 h and 16 h */ assert_eq!((dots_on(&t, 1), dots_on(&t, 2)), (1, 1)); }
#[test] fn nothing_outside_is_read() { /* a template asking for "/etc/hostname" fails with Typeset */ }
#[test] fn the_same_book_gives_the_same_pdf() { assert_eq!(pdf(&book), pdf(&book)); }
```

`dots`, `inside_page` und `missing_glyphs` lesen die Rahmen des gesetzten Dokuments bzw. die Warnungen des Compilers, nicht das Bild.

- [ ] **Step 2:** Run: `cargo test -p core-book render` – Expected: FAIL.
- [ ] **Step 3:** Umsetzen. Schriften von der offiziellen Quelle (GUST/CTAN) laden, Lizenz prüfen und beilegen.
- [ ] **Step 4:** Run: `cargo test -p core-book render` – Expected: PASS.
- [ ] **Step 5:** Ein Musterbuch mit erzeugten Bildern als PNG ansehen (Einband, voller Tag, zwei kurze Tage, Strecke): Nichts überlappt, nichts ist abgeschnitten. Was zu sehen war, gehört in den Bericht.
- [ ] **Step 6:** Commit `Typeset the tour book with Typst`

---

### Task 7: Touren als Quelle und das Programm

**Files:**
- Create: `crates/core-book/src/tours.rs` (Feature `tours`), `tools/book-cli/Cargo.toml`, `tools/book-cli/src/main.rs`, `tools/book-cli/tests/cli.rs`
- Modify: `crates/core-app/src/app.rs` (neben `track_detail`), `crates/core-app/tests/app.rs`, `docs/KOMMANDOZEILE.md`, `docs/DATENQUELLEN.md`, `PLAN.md`

**Interfaces:**
- Consumes: `App::track_detail`, `App::media_path`, `from_folder`, `days`, `copy_all`, `pick`, `make`, `typeset`
- Produces:
  - `core_app::App::track_points(&self, id: Uuid) -> Result<Track, AppError>`
  - `core_book::tours::from_tours(app: &App, ids: &[Uuid], other_days: bool, zone: &dyn Fn(i64) -> i32) -> Result<Source, BookError>`; Fotos von Tagen außerhalb des Tracks nennt `Source::problems` als Zahl, wenn `other_days` falsch ist
  - Programm `book-cli`:

```text
book-cli folder <ordner> -o <buch.pdf> [--amount kurz|normal|viel] [--print] [--png <ordner>] [--keep <ordner>] [--title <text>]
book-cli tours --data <kopie des datenordners> --tour <id oder name> [--tour …] [--login <name>] [--other-days] -o … (wie oben)
book-cli tours --data <kopie> [--login <name>] --list
```

Regeln: Aufnahmezeit eines Fotos: bei `MediaSource::Camera` die gespeicherte; sonst die aus der Datei, und ohne sie keine. `offset_min` einer Tour: aus einem ihrer Fotos, sonst `zone`. Höhen und Aufstieg: `dem_stats`, falls vorhanden, sonst die gespeicherten Werte. Fehlende Fotodateien und Sprachnotizen ohne Text werden mit ihrer Zahl genannt. Flüge werden abgelehnt. Vor dem Öffnen prüft `tours` den Pfad: Zeigt er (auch über Links) auf `~/.local/share/de.zeibig.zerogrid.base`, bricht es ab. Geöffnet wird wie in `crates/core-app/examples/retag_activity.rs` (ohne Abgleich). Ein vorhandenes PDF wird nur mit `--force` ersetzt. `--keep` behält `book.json` und die Fotokopien; sonst liegen sie in einem Ordner von `tempfile` und verschwinden. Die Zone des Rechners kommt aus `jiff`. Ausgabe auf Deutsch: Fortschritt, Probleme, Seitenzahl, zu grobe Fotos.

- [ ] **Step 1: Tests schreiben:**

```rust
// core-app
#[test] fn the_points_of_a_track_come_with_time_and_elevation() { assert_eq!(app.track_points(id)?.segments[0].points[0].ele, Some(500.0)); }
// core-book, feature `tours`
#[test] fn an_imported_photo_without_a_time_has_none_in_the_book() { /* stored time is the start of the tour */ assert_eq!(source.photos[0].taken, None); }
#[test] fn a_photo_taken_in_trail_keeps_its_time() { assert!(source.photos[0].taken.is_some()); }
#[test] fn photos_of_other_days_stay_out_unless_asked_for() { assert_eq!(count(false), 1); assert_eq!(count(true), 3); }
#[test] fn a_flight_is_refused() { assert!(from_tours(&app, &[flight], false, &zone).is_err()); }
#[test] fn a_missing_photo_file_is_named() { assert!(source.problems[0].contains("1 Foto")); }
// book-cli
#[test] fn a_folder_becomes_a_pdf() { /* 5 made photos and a GPX */ assert!(out.status.success()); assert!(pdf.starts_with(b"%PDF")); }
#[test] fn the_folder_of_base_is_refused() { /* HOME set to a temp folder, once direct, once by symlink */ assert!(!out.status.success()); assert!(!db_was_touched); }
#[test] fn an_existing_pdf_is_not_replaced() { assert!(!out.status.success()); assert_eq!(read(&pdf), before); }
#[test] fn the_photos_are_not_changed() { assert_eq!(hashes(&folder), before); }
```

- [ ] **Step 2:** Run: `cargo test -p core-app -p book-cli && cargo test -p core-book --features tours` – Expected: die neuen FAIL.
- [ ] **Step 3:** Umsetzen.
- [ ] **Step 4:** Run: wie Step 2 – Expected: PASS. Dazu `cargo tree -p core-ffi -i typst` – Expected: Fehler „did not match any packages“.
- [ ] **Step 5:** Doku: Abschnitt „Fotobuch“ in `KOMMANDOZEILE.md` mit beiden Aufrufen und dem Kopieren des Datenordners bei beendeter Base; Typst, TeX Gyre Schola und `moxcms` in `DATENQUELLEN.md`; Zeile in `PLAN.md`.
- [ ] **Step 6:** Run: `cargo fmt --all --check && cargo clippy --workspace --exclude vario-app --exclude tauri-plugin-vario-sensors --all-targets -- -D warnings && cargo test --workspace --exclude vario-app --exclude tauri-plugin-vario-sensors` – Expected: grün. (Vorher muss `apps/base/ui/dist` gebaut sein, siehe `docs/ENTWICKELN.md`.)
- [ ] **Step 7:** Commit `Make a tour book from the command line`

---

### Task 8: Probe mit echten Daten (macht die leitende Sitzung selbst, kein Subagent)

Nichts davon kommt ins Repo; alles liegt im Arbeitsordner der Sitzung.

- [ ] **Step 1:** Der Nutzer wandelt in Base die zwei Sprachnotizen der Wanderung vom 29.11.2026 in Text um („Transkribieren“) und beendet Base. Danach nur Datenbank und Medien in einen Ordner der Sitzung kopieren.
- [ ] **Step 2:** `book-cli tours` für die Wanderung, `book-cli folder` für die 77 Fotos vom 13. bis 16. Juli 2013 (in einen eigenen Ordner kopiert), beide in „normal“, je einmal zum Ansehen und mit `--print`.
- [ ] **Step 3:** Alle Seiten als PNG ansehen und mit den Musterseiten vergleichen; Zeit messen. Fehler beheben, nicht beschreiben. Musterwerte dürfen sich dabei ändern, die Tests aus Aufgabe 5 bleiben.
- [ ] **Step 4:** Dem Nutzer beide PDFs auf seinen Schreibtisch legen und nach seinem Urteil fragen. **Halt.**
