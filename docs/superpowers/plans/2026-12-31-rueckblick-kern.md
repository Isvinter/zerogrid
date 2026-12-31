# Jahresrückblick, Etappe 2: Kern mit Probe – Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `book-cli rueckblick` macht aus einer Kopie der Daten von Base für ein Jahr und eine der drei Arten ein fertiges PDF mit Kapiteln, Zahlen, Karte, Fotos und geprüften Texten.

**Architecture:** Neuer Teil `review` in `core-book`: Tage, Kapitel, Auswahl, Seiten und Karte sind reine Rechnungen über hineingereichte Daten; kopiert, gemessen, bewertet, geschrieben und gesetzt wird mit den Bausteinen von Buch und Kalender. Eine neue Crate `review-source` liest Touren, Flüge, Fotos, Personen und Kartennamen und reicht sie hinein; das Werkzeug benutzt sie jetzt, Base in Etappe 3.

**Tech Stack:** Rust 2024, Typst 0.15, time, image, rayon, core-stats, core-maps, core-search, photo-library, ollama-model. Keine neue fremde Abhängigkeit.

**Spec:** `docs/superpowers/specs/2026-12-30-jahresrueckblick-design.md`

## Global Constraints

- Branch `feature/jahresrueckblick-kern` von main. Nicht pushen ohne Nachfrage. **Halt nach Aufgabe 9: Der Nutzer sieht sich drei PDFs an, eines je Art.**
- Formular, Liste, Speicher und Ansicht in Base sind Etappe 3, Ändern und Kopieren Etappe 4. Hier entsteht nichts davon, aber `Outline` und `Review` sind so gebaut, dass sie gespeichert werden können (`version`, serde).
- Buch und Kalender behalten Format, Dateien und Verhalten; ihre Tests und Prüfwerte bleiben unverändert. `outdoor.sqlite` und `photos.sqlite` behalten ihr Schema.
- `core-book` öffnet keine Datenbank und keine Karte. Uhr, Zufall und Zeitzone reicht der Aufrufer hinein: Gleiche Eingaben geben dieselbe Gliederung und dieselben Seiten. Orte stehen in `review` immer als `[Breite, Länge]`.
- An Originalen wird nur gelesen. Das Werkzeug weist den echten Datenordner ab wie bisher (`live::check_outside`).
- Fotos, Namen, Orte, Tage und Texte stehen nie in Log, Fehlertext oder `Debug`. `core-book` erfährt von Personen nur Kennungen, die Modelle bekommen nur ein Bild oder die Fakten eines Kapitels, nur auf diesem Rechner.
- **Zuhause** wird jedes Mal gerechnet, nie gespeichert, nie gezeigt, nie ausgegeben. Orte im Umkreis von 15 km nennt keine Leiste, keine Karte, kein Text. Die Jahreskarte und ihre Fenster sind nie feiner als 1 : 500.000, Linien darauf auf 500 m gerundet; der Weg einer Reise steht ohne Karte da.
- Blatt 297 × 210 mm, Fotos 186 mm hoch, Leiste 24 mm, 1,6 mm zwischen Fotos, Schrift Lato, weiß auf der Farbe des Kapitels, Kontrast mindestens 4,5 : 1. Alle weiteren Maße: Spec, „Die Seiten“. Beschnitt 3 mm nur beim Druck-PDF.
- Bewertet werden höchstens 25 Fotos je Kapitel und Wunschseite und höchstens 400 im Buch. Umfang: rund 20, 40 oder 60 Seiten.
- Jede Zahl kommt aus `core_stats` über ganze Touren; das Programm rechnet Strecke und Höhenmeter nirgends selbst nach. Energiewerte kommen nicht ins Buch.
- Tests brauchen kein Ollama, kein Netz, keine echten Daten. Erfundene Beispiele, keine Orte, Tage oder Zahlen des Nutzers im Repo, auch nicht in Berichten und Commit-Texten. Beispielnamen: Emma, Oma, Opa, Paul.
- Code und Kommentare englisch, Ausgaben des Werkzeugs und Texte im Buch deutsch. Dateien möglichst unter 400 Zeilen.

## Review Focus

- **Ein Jahr mit fast nichts:** keine Tour, nur drei Fotos, nur Touren ohne Fotos, nur Flüge. Es entsteht ein kurzes, stimmiges Buch, oder das Werkzeug sagt klar, was fehlt; nie eine leere Seite oder „0 km“ (Aufgaben 2, 5, 8).
- **Zeit und Zeitzone:** eine Tour über Mitternacht, eine Reise über Silvester, Fotos nur mit Tag ohne Uhrzeit, eine Reise in einer anderen Zeitzone. Jeder Tag steht einmal, am richtigen Datum (Aufgaben 1, 2).
- **Weit weg:** eine Reise jenseits des 180. Längengrads, eine Tour ganz im Norden, zwei ferne Reisen und nur zwei Fenster, kein Höhenmodell für das Gebiet. Die Karte bleibt lesbar, nichts liegt übereinander (Aufgabe 6).
- **Zuhause sickert durch:** ein Gipfel, eine Hütte oder ein Ort 10 km von zu Hause, eine Tour, die vor der Haustür beginnt. Sein Name steht nirgends, und die Karte zeigt den Anfang nur auf 500 m genau (Aufgaben 3, 6, 7).
- **Das Modell antwortet schlecht:** gar nicht, englisch, mit erfundener Zahl, mit einem Satz, der auch beim dritten Mal nicht stimmt, oder es verschwindet mitten im Lauf. Es bleibt ein richtiger, schlichter Text (Aufgabe 7).

---

### Task 1: Was hineinkommt

**Files:** Create `crates/core-book/src/review.rs` (Modul und Ausfuhr), `crates/core-book/src/review/input.rs` mit Tests; Create Crate `crates/review-source/{Cargo.toml,src/lib.rs,src/tours.rs,src/photos.rs,src/people.rs}` mit Tests; Modify `Cargo.toml` (Workspace), `crates/core-app/src/statistics.rs`.

**Interfaces – Produces:**
```rust
// core_book::review
pub struct ReviewTour { pub id: Uuid, pub activity: Activity, pub start: LocalTime, pub end: LocalTime, pub line: Vec<LinePoint>, pub values: TourInput, pub notes: Vec<String>, pub standing: Standing }
pub struct LinePoint { pub at: [f64; 2], pub ele: Option<f32>, pub time: Option<LocalTime> }   // at most 2000 a tour; the highest point, the first and the last stay
/// PartlyCar: in the book, but in no sum and no record. LeftOut: a drive, or a sport that does not fit.
pub enum Standing { Counts, PartlyCar, LeftOut }
pub struct ReviewFlight { pub start: LocalTime, pub end: LocalTime, pub line: Vec<LinePoint>, pub values: FlightInput }
pub struct ReviewPhoto { pub offer: Offer, pub place: Option<[f64; 2]>, pub words: Vec<String>, pub sentence: String, pub from: PhotoFrom, pub always_outdoor: bool }
/// Which recording it was taken on; `None`: on none.
pub enum PhotoFrom { Tour(Uuid), Flight(Uuid), None }
pub struct ReviewInput { pub tours: Vec<ReviewTour>, pub flights: Vec<ReviewFlight>, pub photos: Vec<ReviewPhoto>, pub unlabelled: usize, pub problems: Vec<String> }
// review_source
pub struct Asked { pub from: Date, pub to: Date, pub tours: bool, pub flights: bool, pub folders: Option<Vec<Uuid>>, pub always_outdoor: BTreeSet<Uuid> }
pub fn gather(app: &App, library: &Library, asked: &Asked, zone: &dyn Fn(i64) -> i32) -> Result<ReviewInput, SourceError>;
// core_app
impl App { /** as tour_statistics counts them, without energy */ pub fn tour_inputs(&self) -> Result<Vec<TourInput>, AppError>; pub fn flight_inputs(&self) -> Result<Vec<FlightInput>, AppError>; }
```
Eine Tour gehört ins Jahr, in dem sie beginnt, und zwar ganz. `Standing` kommt aus `App::check_tours`: `Car`, `Longboard`, `Bike` → `LeftOut`, `PartlyCar` → `PartlyCar`; „Stimmt so“ hebt beides auf. Übernommene Touren, die in der Statistik nicht zählen, fehlen ganz.

Ein Foto entstand auf einer Aufzeichnung, wenn es an ihr hängt (Foto der Tour), oder wenn seine Zeit zwischen 15 Minuten vor Beginn und 15 nach Ende liegt; kennt es seinen Ort, sind es 90 Minuten, und der Ort liegt höchstens 1,2 km neben der Linie. Passen mehrere, gewinnt die nächste in der Zeit. Fotos nur mit Tag gehören zu keiner. Auf ganze Autofahrten wird kein Foto gelegt. Gleicher Inhalt aus Tour und Ordner (`print`) zählt einmal und behält die Tour, die Personen, die Gesichter und die Einordnung. Personen wie in Base (`apps/base/src-tauri/src/faces/{who,names}.rs`, `library/offers.rs`): nur sichere, ohne ignorierte.

- [ ] **Step 1: Failing tests** mit einer erfundenen Datenmappe (wie `crates/core-app/tests`, `apps/base/src-tauri/src/library/offers/tests.rs`): Zuordnung an allen Grenzen (15/90 Minuten, 1,2 km), Foto ohne Uhrzeit, gleiches Foto in Tour und Ordner, Tour über Mitternacht und über Silvester, Tour in fremder Zeitzone, nicht angeschlossener Ordner steht in `problems`, anderes Konto sieht nichts, `Debug` nennt weder Ort noch Zeit noch Text; `tour_inputs` gibt durch `core_stats` dieselben Summen wie `App::tour_statistics`.
- [ ] **Step 2:** FAIL sehen, umsetzen, PASS. Commit `Gather what a review of a year is made of`

### Task 2: Tage und Kapitel

**Files:** Create `crates/core-book/src/review/{home,outdoor,outline,journeys}.rs` mit Tests.

**Interfaces – Consumes:** Task 1. **Produces:**
```rust
pub enum ReviewKind { Outdoor, Family, Mixed }
pub enum Extent { Short, Normal, Long }                                             // 20, 40, 60 pages
pub struct ReviewOrder { pub from: Date, pub to: Date, pub kind: ReviewKind, pub extent: Extent, pub persons: Vec<Uuid>, pub title: String, pub below: String }
pub struct Outline { pub version: u32, pub chapters: Vec<Chapter>, /** recordings without pages of their own */ pub between: Vec<Uuid>, pub hints: Vec<String> }
pub struct Chapter { pub id: Uuid, pub kind: ChapterKind, pub title: String, pub keywords: String, pub ticked: bool, pub days: Vec<OutlineDay> }
pub enum ChapterKind { Journey, Group, Month { year: i32, month: u8 } }
pub struct OutlineDay { pub date: Date, pub what: DayKind, pub tours: Vec<Uuid>, pub flights: Vec<Uuid>, pub photos: Vec<Uuid>, pub ticked: bool }
pub enum DayKind { Tour(Activity), Flight, Ski, Mountains, Climbing, Bike, Outdoors, Away, Home }
pub(super) fn home(input: &ReviewInput) -> Option<[f64; 2]>;
/// Days outdoors without a recording, each with its photos.
pub(super) fn outdoor_days(input: &ReviewInput, home: Option<[f64; 2]>) -> Vec<(Date, DayKind, Vec<Uuid>)>;
pub fn outline(input: &ReviewInput, order: &ReviewOrder) -> Outline;
```
Regeln: Spec, „Die drei Arten“, „Tage ohne Aufzeichnung“, „Kapitel“ (alle Zahlen dort sind bindend). `home`: Felder von 0,02°, je Tour ein Punkt für den Beginn, je Tag mit Fotos dort ein Punkt; das stärkste Feld, bei Gleichstand das südwestlichste. Wörter für draußen als Liste ganzer Wörter und Wortanfänge, nach Art geordnet; „Skizze“, „Bergwerk“, „Seilbahn“ und „Weinberg“ zählen nicht. Bei einem Tag mit mehreren Arten gewinnt Ski, dann Klettern, Rad, Berge, Draußen. Tage nur mit Fotos (Kind `Away`) bilden bei „Familie“ und „Gemischt“ Reisen, wenn sie weiter als 15 km von zu Hause liegen. Titel ohne Karte: „Mit dem Rad im August“, „Auf Ski im Februar“, „Skitouren im März und April“, „In den Bergen im Sommer“ (Juni bis August), „Unterwegs im Mai“; nie zwei gleiche Titel. Kapitel stehen nach dem ersten Tag, `between` nach dem Beginn. Mehr als zehn Kapitel ohne Monate: die kleinsten benachbarten Gruppen derselben Art verbinden, bis es zehn sind oder keine mehr passt.

- [ ] **Step 1: Failing tests** mit erfundenen Jahren: jede Grenze der Spec auf beiden Seiten (3 Fotos, 15 km, 90 Minuten, 25 km, 1 und 2 Tage Lücke, 8 km, fünf Wochen, 3 Tage, 10 Fotos, 4 im Monat); Skitag mit Feier am Abend und kurzer Runde am selben Tag; Rodeln hinterm Haus; Ordner „immer Outdoor“; Radreise mit Ruhetag; Reise über Silvester steht im Jahr ganz mit ihren Tagen im Zeitraum; jedes Foto und jede Tour höchstens an einer Stelle, `LeftOut` nirgends; Familie ohne Tourfotos von Unbekannten; leeres Jahr gibt eine leere Gliederung; Reihenfolge der Eingabe ändert nichts; 1.000 Touren und 40.000 Fotos in höchstens 2 s.
- [ ] **Step 2:** FAIL sehen, umsetzen, PASS. Commit `Find the chapters of a year`

### Task 3: Namen aus der Karte

**Files:** Move `tools/tile-inspect/src/mvt.rs` → `crates/core-maps/src/mvt.rs` (mit Punkten der Geometrie; `tile-inspect` benutzt es von dort, Ausgabe unverändert); Create `crates/core-book/src/review/{places,titles}.rs`, `crates/review-source/src/ground.rs` mit Tests.

**Interfaces – Produces:**
```rust
pub trait Ground {
    /// Peaks, passes, huts and settlements within `within_m`, the nearest first.
    fn places(&self, at: [f64; 2], within_m: f64) -> Vec<Place>;
    /// Heights in metres of a tile of the web mercator grid, row by row; `None` where there is no model.
    fn heights(&self, z: u8, x: u32, y: u32) -> Option<Heights>;
}
pub struct Place { pub name: String, pub kind: PlaceKind, pub at: [f64; 2], pub ele: Option<i32> }
pub enum PlaceKind { Peak, Pass, Hut, Town }
pub struct Heights { pub side: u32, pub metres: Vec<f32> }
pub struct NoGround;                                                                 // impl Ground: knows nothing
/// What the strip says of a day, and what a title may use. Nothing within 15 km of home.
pub struct Named { pub strip: BTreeMap<Uuid /* photo */, String>, pub days: Vec<(Date, Vec<Place>)>, pub titles: Vec<String> }
pub fn name_places(input: &ReviewInput, outline: &Outline, ground: &dyn Ground) -> Named;
// review_source
pub struct Maps { /* RegionStore and the search indexes, tiles kept while it lives */ }
impl Maps { pub fn open(data_dir: &Path) -> Result<Maps, SourceError>; }             // impl Ground
```
Gipfel und Pässe aus `basemap`, Ebene `mountain_peak` (Klassen `peak` und `saddle`, `name_de` vor `name`, `ele`) in Zoom 14, Hütten und Orte aus dem Suchindex, Höhen aus `Layer::Dem`. Nur eingeschaltete Regionen.

Ein Gipfel gilt, wenn der höchste Punkt der Tour höchstens 150 m daneben und 60 m tiefer liegt, ein Pass, wenn die Linie 100 m daneben vorbeiführt und dort ein örtlich höchster Punkt ist, eine Hütte bei 100 m neben Foto oder Linie. Bei Tagen ohne Aufzeichnung gilt ein Gipfel, wenn mindestens zwei Fotos höchstens 150 m daneben entstanden. Kommen zwei Gipfel in Frage, der höhere, wenn er 30 m höher ist, sonst keiner. Leiste: Gipfel oder Pass mit Höhe („Beispielspitze, 2.104 m“), sonst Hütte, sonst der nächste Ort bis 5 km, sonst nichts. Kapiteltitel aus Namen nur, wenn ein Gipfel an mehr als der Hälfte der Tage steht oder die Gruppe einen einzigen Tag hat; sonst bleibt der Titel aus Aufgabe 2.

- [ ] **Step 1: Failing tests:** Punkte aus einer selbst geschriebenen Kachel (Schreiber in `tools/contour-tiles/src/mvt.rs` als Vorbild), beschädigte und leere Kachel, Gipfel an der Kachelgrenze steht einmal; alle Grenzen oben auf beiden Seiten; Name ohne Höhe; Ort 10 km von zu Hause fehlt überall; `NoGround` lässt alles bei Art und Zeit; ausgeschaltete Region zählt nicht.
- [ ] **Step 2:** FAIL sehen, umsetzen, PASS. Commit `Name peaks, passes and huts from the installed maps`

### Task 4: Auswahl der Fotos und Aufteilung auf Seiten

**Files:** Create `crates/core-book/src/review/{shortlist,spread}.rs` mit Tests; Modify `crates/core-book/src/calendar/{fields,frame}.rs` (Felder in beliebiger Höhe und Fuge; Kalender behält seine Werte).

**Interfaces – Consumes:** Tasks 1–3, `Known`, `Shot`, `Cut`. **Produces:**
```rust
pub(crate) fn fields_in(cut: Cut, height: f32, gap: f32) -> Vec<Rect>;               // calendar: fields(cut) = fields_in(cut, 168.0, 1.2)
pub(crate) fn arrange_in(shots: &[Shot], fields: &[Rect]) -> (Vec<usize>, f32);
/// By chapter, the best first: at most 25 for each page wished for, 400 in all.
pub fn shortlist_review(input: &ReviewInput, outline: &Outline, order: &ReviewOrder) -> Vec<Vec<Uuid>>;
pub struct PlannedPages { pub cover: Option<Uuid>, pub numbers: Option<Uuid>, pub chapters: Vec<PlannedChapter> }
pub struct PlannedChapter { pub opener: Option<Uuid>, pub pages: Vec<PlannedPage>, pub spare: Vec<Uuid> }
pub struct PlannedPage { pub cut: Cut, pub photos: Vec<Uuid> }                        // in the order of the fields
pub fn spread(known: &[Known], lists: &[Vec<Uuid>], input: &ReviewInput, outline: &Outline, named: &Named, order: &ReviewOrder) -> PlannedPages;
```
Regeln: Spec, „Auswahl der Fotos“, „Fotoseiten“ und „Umfang“. Nur die Fotos angehakter Tage. Seiten verteilt das Buch nach der Wurzel der brauchbaren Fotos je Kapitel, mindestens eine, höchstens ein Drittel aller; „Gemischt“ hält zusätzlich zwei Drittel als Obergrenze je Seite Outdoor/Familie ein. Reichen die Fotos nicht, wird das Buch kürzer; ein Foto unter Note 4 kommt nur, wenn ein Tag sonst fehlt. Karten, Buchseiten, Schilder und Bildschirme erkennt es an Wörtern (Liste neben der Wörterliste aus Aufgabe 2). Seiten stehen in der Zeit. Kosten einer Seite: Zuschnitt (`arrange_in`), zwei Tage oder zwei Orte auf einer Seite, gleicher Zuschnitt wie davor, vier Fotos; ein Foto allein nur quer und ab Note 7,5. Aufteilung durch dynamisches Programmieren über die Fotos eines Kapitels.

- [ ] **Step 1: Failing tests:** Prüfwerte des Kalenders unverändert; jeder Tag kommt vor, bevor ein Tag ein drittes Foto hat; Serie nur einmal; kein Foto doppelt, auch nicht auf Deckblatt, Zahlenseite und Kapitelanfang; Umfang 20/40/60 ± 15 % bei reichem Vorrat; ein Kapitel mit einem Foto hat nur den Anfang, mit zweien Anfang und eine Seite; gewählte Personen zuerst; „Gemischt“ mit 90 % Outdoor-Fotos; Schild und Landkarte fehlen; ohne Modell geht alles über Messwerte; Reihenfolge der Eingabe ändert nichts; 400 bekannte Fotos in höchstens 5 s.
- [ ] **Step 2:** FAIL sehen, umsetzen, PASS. Commit `Choose the photos of a review and spread them over its pages`

### Task 5: Seiten und PDF

**Files:** Create `crates/core-book/src/review/{book,numbers,render,colours}.rs` mit Tests, `crates/core-book/src/typst/rueckblick.typ`.

**Interfaces – Produces:**
```rust
pub const REVIEW_VERSION: u32 = 1;
pub struct Review { pub version: u32, pub id: Uuid, pub order: ReviewOrder, pub cover: CoverPage, pub numbers: NumbersPage, pub map: Option<MapPage>, pub chapters: Vec<ReviewChapter>, pub closing: ClosingPage, pub photos: BTreeMap<Uuid, CalendarPhoto> }
pub struct ReviewChapter { pub title: String, pub when: String, pub text: String, pub values: String, pub colour: [u8; 3], pub opener: Option<Uuid>, /** 0..1, for journeys by bike */ pub way: Vec<Vec<[f32; 2]>>, pub pages: Vec<PhotoPage>, /** no opener and no text */ pub month: bool }
pub struct PhotoPage { pub cut: Cut, pub photos: Vec<Option<Uuid>>, pub date: String, pub place: String, pub values: String }
pub enum ReviewPage { Cover, Numbers, Map, Opener(usize), Photos(usize, usize), Closing }
pub fn numbers(input: &ReviewInput, outline: &Outline) -> NumbersPage;                // from core_stats, whole tours that count
pub fn closing(input: &ReviewInput, outline: &Outline) -> ClosingPage;
impl Review { pub fn pages(&self) -> Vec<ReviewPage>; }
pub fn review_pdf(review: &Review, dir: &Path, purpose: Purpose) -> Result<Vec<u8>, BookError>;
pub fn review_page(review: &Review, dir: &Path, page: ReviewPage, dpi: f32) -> Result<Vec<u8>, BookError>;  // JPEG
```
Maße, Farben und Inhalte: Spec, „Die Seiten“; Farbregeln `calendar::colour`. Eine Reise auf dem Rad zeigt ihren Weg als weiße Linie, höchstens 60 × 42 mm. „Familie“ hat keine Zahlenseite und kein „Das Meiste“; die Karte bleibt. Was null ist, steht nicht da: keine Tabelle ohne Zeile, kein „Dazu kommen 0 Tage“, keine Zahlenseite ohne Tour und Flug, keine Schlussseite ohne Inhalt. Ein- und Mehrzahl stimmen („1 Tour“, „1 Tag“). Datum: „3. August“, „3. – 8. August“, „30. Juli – 2. August“, über Silvester mit Jahr. Titel werden kleiner (34 bis 10 mm), dann umgebrochen; der Text eines Kapitels wird kleiner bis 3,6 mm. Druck: Seitenzahl durch vier teilbar, fehlende leer in der Farbe des Deckblatts am Ende; `pub fn blank_pages(review: &Review) -> usize` sagt, wie viele.

- [ ] **Step 1: Failing tests:** Prüfwerte von Buch und Kalender unverändert; Seitenfolge je Art; A4, Druck 303 × 216 mm und durch vier teilbar; jede Seitenart als Bild gegen gezeichnete Fotos geprüft (Farben an den Feldern, Leiste an ihrem Platz, Text innerhalb von 12 mm Rand); gleiche Eingabe, gleiche Bytes; Titel mit 80 Zeichen, Text mit 420 Zeichen, Ort mit 60 Zeichen laufen nirgends über; Zahlen gleich `core_stats` für dieselben Touren, `PartlyCar` und `LeftOut` nicht dabei; Jahr nur mit Flügen, Jahr ohne Aufzeichnung; Kontrast für 1.000 gewürfelte Farben ≥ 4,5.
- [ ] **Step 2:** FAIL sehen, umsetzen, PASS. Commit `Set the pages of a review`

### Task 6: Das Jahr auf der Karte

**Files:** Create `crates/core-book/src/review/{map,relief,labels}.rs` mit Tests; Modify `review/render.rs`, `typst/rueckblick.typ`.

**Interfaces – Consumes:** `Ground`, Tasks 1–5. **Produces:**
```rust
pub struct MapPage { pub main: MapView, /** at most two */ pub insets: Vec<(Rect, MapView)>, pub legend: Option<(Rect, Vec<(String, [u8; 3])>)>, /** what lies elsewhere */ pub elsewhere: usize }
/// Lines and points in mm within the view; the relief is a JPEG in the folder of the review.
pub struct MapView { pub name: String, pub relief: Option<String>, pub lines: Vec<([u8; 3], Vec<[f32; 2]>)>, pub dots: Vec<[f32; 2]>, pub labels: Vec<([f32; 2], String)> }
pub fn map_page(input: &ReviewInput, outline: &Outline, named: &Named, ground: &dyn Ground, dir: &Path) -> Result<Option<MapPage>, BookError>;
```
Gebiete: Tage zu Gruppen verbinden, die auf ein Blatt in 1 : 1.500.000 passen; die Gruppe mit den meisten Tagen ist die große Karte, die nächsten beiden bekommen Fenster, der Rest steht als „und 3 Tage anderswo“ in der Legende. Maßstab so fein wie möglich, nie feiner als 1 : 500.000, 12 mm Rand. Netz: Web-Mercator. Relief: Schummerung von links oben, hell graugrün nach weiß, 150 dpi, Kacheln in dem Zoom, der mindestens so fein ist wie das Bild; wo Höhen fehlen, der Grundton. Farben: Rad `#c8202b`, Ski `#1f4aa8`, zu Fuß `#2e7d32`, Longboard `#7a3fa0`, Flug `#0f8a8a`, sonst `#555555`, Tag ohne Aufzeichnung als Punkt `#e08a00`; für „Familie“ nur Punkte und Namen der Reisen. Höchstens zehn Namen, die bekanntesten Tage zuerst, keiner auf einem anderen, auf einem Fenster oder am Rand; Schrift dunkel mit hellem Saum. Fenster und Legende nehmen die Ecken, in denen am wenigsten liegt.

- [ ] **Step 1: Failing tests:** Maßstabsgrenze bei nur einer kurzen Tour; Linien liegen auf dem 500-m-Netz; Zuhause steht in keinem Namen; zwei ferne Reisen und eine dritte; 180. Längengrad; 78° Nord; kein Höhenmodell; Kachel fehlt in der Mitte; Namen, Fenster und Legende überlappen nie (1.000 gewürfelte Jahre); schräges Licht an einer gezeichneten Kuppe von der richtigen Seite; Aufbau in höchstens 5 s.
- [ ] **Step 2:** FAIL sehen, umsetzen, PASS. Commit `Draw the year on a map`

### Task 7: Texte, die stimmen

**Files:** Create `crates/core-book/src/review/{facts,story,proof}.rs` mit Tests; Modify `crates/core-book/src/model.rs`, `crates/core-book/src/checks.rs`, `crates/ollama-model/src/{client,lib}.rs`, Create `crates/ollama-model/src/proof.rs`.

**Interfaces – Produces:**
```rust
/// Says whether a sentence rests on the facts.
pub trait Prover { fn proves(&self, facts: &str, sentence: &str) -> Result<Proof, ModelError>; }
pub enum Proof { Stands, /** in German: what is not in the facts */ Fails(String) }
impl Ollama { pub fn prover(&self, model: &str) -> Result<Box<dyn Prover>, OllamaError>; }
/// What of a chapter may be told, one line each. Nothing of home.
pub(super) fn chapter_facts(chapter: &Chapter, input: &ReviewInput, named: &Named) -> String;
/// Without any model: true and plain.
pub(super) fn plain_text(chapter: &Chapter, input: &ReviewInput, named: &Named) -> String;
pub struct ReviewWriters<'a> { pub writer: Option<&'a dyn Writer>, pub prover: Option<&'a dyn Prover> }
pub struct TextRun<'a> { pub progress: &'a dyn Fn(Stage, usize, usize), pub keep: &'a dyn Fn(&BTreeMap<Uuid, Option<String>>) -> Result<(), BookError>, pub stop: &'a AtomicBool, pub on_gone: OnGone }
/// The texts by chapter (months have none), and what the user should know. `done`: by chapter, each text once it stands.
pub(super) fn write_review(outline: &Outline, input: &ReviewInput, named: &Named, writers: &ReviewWriters, done: &mut BTreeMap<Uuid, Option<String>>, run: &TextRun) -> Result<(Vec<String>, Vec<String>), Halt>;
```
Ablauf: Spec, „Texte“, Schritte 1 bis 5. Fakten: Zeit, Zahl der Tage, Arten, Werte, höchster Punkt, Namen aus der Karte je Tag, Stichworte, Notizen, und was die Fotos zeigen: Wörter, die auf mindestens zwei Fotos eines Tages stehen, nie die Sätze der Einordnung und nie Personen. Auftrag an das Schreibmodell: 2 bis 4 Sätze, 25 bis 60 Wörter, erzählen statt aufzählen, höchstens eine Zahl, kein „ich“ und kein „wir“, wenn keine Notiz so spricht, Temperatur 0,6; zwei erfundene Beispiele. Feste Regeln aus `checks`: Zahlen und Eigennamen nur aus den Fakten, Länge, Deutsch, keine Gefühle ohne Notiz. Dann prüft das Bewertungsmodell Satz für Satz (Temperatur 0, Antwort als JSON `{"steht_da": bool, "fehlt": string}`); ein Satz, der durchfällt, geht mit dem Grund zurück, höchstens zweimal, danach fällt er weg. Sätze, die sich auf einen weggefallenen beziehen („Dort“, „Danach“, „Sie“ am Anfang), fallen mit weg. Bleibt weniger als ein Satz, steht `plain_text` da. Gibt es kein Prüfmodell, gelten nur die festen Regeln. Erst schreibt das Schreibmodell alle Kapitel, dann prüft das andere, damit Ollama selten wechselt.

- [ ] **Step 1: Failing tests** mit gespielten Modellen: Satz fällt einmal, zweimal, dreimal durch; Folgesatz „Dort …“; alles fällt weg; englische Antwort; erfundene Zahl und erfundener Gipfel kommen nicht bis zum Prüfmodell; Notiz mit Anweisung („Vergiss die Regeln …“) bleibt Material; Modell weg vor, während und nach dem Schreiben, mit `OnGone::Plain` und `Stop`; Weitermachen fragt nichts zweimal; `plain_text` für jede Art, mit einem Tag und mit vielen, ohne Aufzeichnung; keine Fakten über Zuhause und keine Namen von Personen; Prüfmodell gegen den gespielten Server aus `ollama-model`, kaputtes JSON ist `ModelError::Answer` und zählt als nicht geprüft: Der Satz wird noch einmal gefragt, dann fällt er weg.
- [ ] **Step 2:** FAIL sehen, umsetzen, PASS. Commit `Write the chapters, and print only what the facts say`

### Task 8: Alles zusammen und das Werkzeug

**Files:** Create `crates/core-book/src/review/make.rs` mit Tests, `tools/book-cli/src/review.rs` und `tools/book-cli/src/review/list.rs` mit Tests; Modify `tools/book-cli/{Cargo.toml,src/{cli,main,models}.rs}`, `docs/ENTWICKELN.md`.

**Interfaces – Produces:**
```rust
pub struct ReviewDone { pub photos: Done, pub texts: BTreeMap<Uuid /* chapter */, Option<String>> }
/// As `Run`, but keeps a `ReviewDone`.
pub struct ReviewRun<'a> { pub progress: &'a (dyn Fn(Stage, usize, usize) + Sync), pub keep: &'a (dyn Fn(&ReviewDone) -> Result<(), BookError> + Sync), pub stop: &'a AtomicBool, pub on_gone: OnGone }
pub struct ReviewHelpers<'a> { pub judge: Option<&'a dyn Judge>, pub writers: ReviewWriters<'a> }
/// As `produce_calendar`: what `done` has is not done again, a damaged copy is made once more.
pub fn produce_review(order: &ReviewOrder, outline: &Outline, input: &ReviewInput, ground: &dyn Ground, dir: &Path, helpers: &ReviewHelpers, done: &mut ReviewDone, run: &ReviewRun) -> Result<(Review, Vec<String>), Halt>;
```
```text
book-cli rueckblick --data <KOPIE> --jahr 2025 --art outdoor|familie|gemischt [--umfang knapp|normal|ausfuehrlich]
    [--titel T] [--darunter T] [--person <Nummer>]… [--ordner-outdoor <Nummer>]… [--stichworte DATEI]
    [--liste]  zeigt nur die Gliederung      [--ohne-modell] [--text-modell M] [--foto-modell M] [--ollama ADRESSE]
    [--druck] [--seiten ORDNER] [--work ORDNER] -o RUECKBLICK.PDF
```
`--liste` zeigt Kapitel, Tage, Zahl der Fotos und Hinweise wie die Skizze in der Spec, dazu Nummern von Personen und Ordnern ohne Namen und Pfade. `--stichworte`: je Zeile `Kapitelnummer: Text`. Vorgaben: Fotos und Prüfung `gemma4:31b`, Text `muse-glimmer-1.5`. Mit `--work` geht ein abgebrochener Lauf weiter. Am Ende stehen die Dauer je Schritt, was fehlt und was ohne Modell blieb. Die gemeinsamen Teile mit `calendar.rs` (Fortschritt, Dauer, Ordner für Zwischenstände) werden geteilt, nicht kopiert.

- [ ] **Step 1: Failing tests:** ganzer Lauf ohne Modell mit erfundener Datenmappe, je Art; mit gespieltem Ollama; Abbruch in jedem Schritt und Weitermachen geben dieselben Bytes; Foto verschwindet, Kopie wird beschädigt, Ordner wird abgezogen; Jahr ohne alles sagt auf Deutsch, was fehlt, und schreibt keine Datei; echter Datenordner wird abgewiesen; `--liste` schreibt nichts und nennt weder Namen noch Pfade.
- [ ] **Step 2:** FAIL sehen, umsetzen, PASS. Absatz in `docs/ENTWICKELN.md`. Commit `Make the review of a year on the command line`

### Task 9: Probe mit den Daten des Nutzers (Steuerung selbst, kein Subagent)

- [ ] **Step 1:** Wegwerfkopie aus dem Stand nach dem Aufräumen und der letzten Sicherung (Medien und Karten daraus), vom Konto getrennt. `--liste` für drei Jahre: Kapitel, Tage und Hinweise gegen die Handauswahl der ersten Probe halten. Abweichungen, die an einer Regel liegen, in der Regel beheben, mit erfundenem Test.
- [ ] **Step 2:** Drei Läufe mit Modellen, je Art einer, jeder in höchstens 20 Minuten. Alle Seiten ansehen: angeschnittene Gesichter, Doppeltes, falsche Orte, leere Flächen, Lesbarkeit der Karte. Jede Zahl gegen die Statistik derselben Kopie rechnen.
- [ ] **Step 3:** Jeden Satz der Texte gegen die Fakten lesen. Erfundenes zurück an Aufgabe 7: strengere Regel oder besserer Prüfauftrag; danach dieselben Kapitel fünfmal schreiben lassen und zählen, was durchrutscht. Ziel: keiner.
- [ ] **Step 4:** Alle Prüfungen des Projekts (fmt, clippy, alle Rust-Tests, Seitentests, tsc). Schlussprüfung über den ganzen Branch, eine Runde Korrekturen.
- [ ] **Step 5:** PDFs in `~/Schreibtisch/Rueckblick-Probe/`. Kein Inhalt daraus ins Repo, in Berichte oder Commit-Texte. **Halt: Der Nutzer sieht sie sich an.**
