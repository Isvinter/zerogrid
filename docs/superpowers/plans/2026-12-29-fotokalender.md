# Fotokalender – Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Base schlägt aus Touren- und Familienfotos einen Wandkalender in A4 quer vor, der sich ändern, kopieren und als PDF speichern lässt.

**Architecture:** Neuer Teil `calendar` in `core-book`: Feiertage, Felder, Auswahl und Blätter sind reine Rechnungen; kopiert, gemessen, bewertet und gesetzt wird mit den Bausteinen des Fotobuchs. Base reicht die Fotos mit Datum, Personen-Kennungen und Orten der Gesichter hinein, führt den Lauf im Hintergrund und zeigt die Blätter in „Kreativ“. Kalender liegen in `calendars/<id>/`, neben `books/`.

**Tech Stack:** Rust 2024, Typst 0.15, time, image, rayon, face-prints und photo-library (nur Werkzeug und Base), Tauri 2.12, TypeScript ohne Framework.

**Spec:** `docs/superpowers/specs/2026-12-29-fotokalender-design.md`

## Global Constraints

- Branch `feature/fotokalender`. Nicht pushen ohne Nachfrage. **Drei Halte: nach Aufgabe 5, 8 und 11.**
- Format, Dateien und Verhalten der Fotobücher ändern sich nicht; ihre Tests und Prüfwerte bleiben, wie sie sind.
- `outdoor.sqlite` bleibt bei Schema 18, `photos.sqlite` bei 2.
- An Fotos, Touren, Ordnern und Personen wird nur gelesen. Originale verlassen ihren Ort nicht, gedruckt werden Kopien.
- Ein Foto, ein Name oder ein Geburtstag steht nie in Log, Fehlertext oder `Debug`. `core-book` erfährt keine Namen, das Modell bekommt nur das Bild und nur auf diesem Rechner.
- Alles hat einen Besitzer; ein Konto sieht, zählt und ändert nichts vom anderen.
- Es entsteht immer nur eines, Buch oder Kalender; das Einordnen wartet so lange.
- Blatt 297 × 210 mm, Fotos 168 mm hoch, Leiste 42 mm, 1,2 mm zwischen Fotos. Zuschnitte und Anteile wie in der Spec. In der Leiste nichts näher als 8 mm am Rand; Beschnitt 3 mm nur beim Druck-PDF.
- Schrift Lato Regular und Bold, beigelegt mit OFL. Monat und Jahr 9,5 mm, Tage 6,0 mm, Wochentage 3,7 mm, Eintragungen 4,6 mm. Kontrast mindestens 4,5 : 1.
- Vorauswahl höchstens 25 Fotos je Monat, Bewertung höchstens 150 je Kalender; nach dem Erstellen bleiben je Monat höchstens 8 Fotos außerhalb der Blätter. Grob heißt unter 150 dpi.
- Tests brauchen kein Ollama, kein Netz, keine echten Fotos. Echte Fotos und Namen kommen nicht ins Repo und nicht in Berichte. Beispielnamen: Emma, Oma, Opa, Paul.
- Die Uhr und den Zufall liest nur, wer sie hineinreicht: Gleiche Eingaben geben denselben Kalender.
- Code und Kommentare englisch, Oberfläche und Doku deutsch, in der Oberfläche kein „du“. Dateien möglichst unter 400 Zeilen.

## Review Focus

- **Ein Kalender über den Jahreswechsel** (Juli 2027 bis Juni 2028, mit Schaltjahr): Jahr, Wochentage, Ostern, „nur 2028“ und „wird 3“ stimmen auf jedem Blatt (Aufgaben 1, 4).
- **Sehr wenige Fotos:** gar keins, eins, nur Hochformate, nur aus zwei Monaten. Der Kalender entsteht oder sagt klar, was fehlt; leere Felder haben „Foto wählen“ (Aufgaben 3, 5, 8).
- **Fotos verschwinden während oder nach dem Erstellen:** SSD abgezogen, Datei gelöscht, Datei unlesbar. Der Lauf geht mit den anderen weiter, ein fertiger Kalender bleibt ganz (Aufgaben 5, 7).
- **Lange und viele Eintragungen:** acht Geburtstage im Dezember, ein Name mit 60 Zeichen, Emoji, kyrillische Buchstaben. Nichts läuft über den Rand, nichts fehlt ohne Hinweis (Aufgabe 4).
- **Rückgängig über Kreuz:** Foto von Mai nach August getauscht, August auf 3 Fotos, Mai „wie vorgeschlagen“, dann alles einzeln zurück. Kein Foto steht je doppelt, am Ende ist alles wie vorher (Aufgabe 9).

---

## Teil 1: Kern mit Probe

### Task 1: Feiertage und Tage

**Files:** Create `crates/core-book/src/calendar.rs` (Modul und Ausfuhr), `crates/core-book/src/calendar/{holidays,days}.rs` mit Tests; Modify `crates/core-book/src/lib.rs`. Alles Öffentliche heißt `core_book::calendar::…`, damit es nicht mit den Namen des Buchs zusammenstößt.

**Interfaces – Produces:**
```rust
pub enum Land { BadenWuerttemberg, Bayern, Berlin, Brandenburg, Bremen, Hamburg, Hessen, MecklenburgVorpommern, Niedersachsen, NordrheinWestfalen, RheinlandPfalz, Saarland, Sachsen, SachsenAnhalt, SchleswigHolstein, Thueringen }
/// Holidays of only a part of a Land.
pub enum Regional { MariaeHimmelfahrt, Friedensfest, Fronleichnam }
impl Land { pub const ALL: [Land; 16]; pub fn german(self) -> &'static str; /** with whether it is ticked at first */ pub fn regional(self) -> &'static [(Regional, bool)]; }
/// `land: None`: no holidays at all.
pub struct Holidays { pub land: Option<Land>, pub regional: BTreeSet<Regional> }
pub fn easter(year: i32) -> Date;
pub fn holidays(year: i32, of: &Holidays) -> Vec<(Date, &'static str)>;          // sorted
pub struct OwnDay { pub id: Uuid, pub text: String, pub month: u8, pub day: u8, pub kind: OwnKind }
pub enum OwnKind { Birthday { born: Option<i32> }, Yearly, Once(i32) }
pub struct Sheet { pub year: i32, pub month: u8, pub days: Vec<Cell>, pub entries: Vec<DayEntry> }
pub struct Cell { pub day: u8, pub weekday: Weekday, pub free: bool, pub marked: bool }   // free: Sunday or holiday
pub struct DayEntry { pub day: u8, pub text: String, pub own: Option<Uuid> }
pub fn sheet(year: i32, month: u8, of: &Holidays, own: &[OwnDay], hidden: &BTreeSet<Uuid>) -> Sheet;
```
Überall: Neujahr, Karfreitag, Ostersonntag, Ostermontag, Tag der Arbeit, Christi Himmelfahrt, Pfingstsonntag, Pfingstmontag, Tag der Deutschen Einheit, 1. und 2. Weihnachtstag. Dazu: Heilige Drei Könige BW BY ST; Frauentag BE MV; Fronleichnam BW BY HE NW RP SL; Mariä Himmelfahrt SL; Weltkindertag TH; Reformationstag BB HB HH MV NI SN ST SH TH; Allerheiligen BW BY NW RP SL; Buß- und Bettag SN (Mittwoch vor dem 23. November); 17. Juni 2028 BE. Mit Haken: Mariä Himmelfahrt (an) und Friedensfest am 8. August (aus) BY, Fronleichnam (aus) SN TH.

- [ ] **Step 1: Failing tests:** Ostern 2026–2035 gegen feste Daten (2026-04-05, 2027-03-28, 2028-04-16, 2029-04-01, 2030-04-21, 2031-04-13, 2032-03-28, 2033-04-17, 2034-04-09, 2035-03-25); Zahl und Namen je Land für 2026 als Tabelle im Test; Berlin 2028 mit, 2027 ohne 17. Juni; Haken wirken nur in ihrem Land; `None` hat keine. `sheet`: Februar 2028 hat 29 Tage und beginnt am Dienstag; „Emma wird 3“, im Geburtsjahr selbst und davor kein „wird“, ohne Jahr „Geburtstag Emma“; 29. Februar steht 2027 am 28.; `Once(2028)` nur 2028; Ausgeblendetes fehlt samt Punkt; zwei Einträge am selben Tag bleiben beide.
- [ ] **Step 2:** FAIL sehen, umsetzen, PASS.
- [ ] **Step 3:** Die Tabelle für alle Länder 2026–2035 einmal mit einer unabhängigen Liste vergleichen (Quelle in den Bericht; Abweichungen an der Landesgesetzgebung klären). Commit `Know the holidays of all Länder without the net`

### Task 2: Felder, Ausschnitt, Zuschnitt

**Files:** Create `crates/core-book/src/calendar/{fields,frame}.rs` mit Tests.

**Interfaces – Consumes:** `Rect`, `Crop`, `dpi_of`. **Produces:**
```rust
pub enum Cut { One, Halves, WideLeft, WideRight, TwoRight, TwoLeft, ThreeTall, ThreeRight, ThreeLeft, Four }
impl Cut { pub fn count(self) -> usize; pub fn of(count: usize) -> &'static [Cut]; /** the same, not mirrored */ pub fn alike(self, other: Cut) -> bool; }
/// In mm on the page, the largest first.
pub fn fields(cut: Cut) -> Vec<Rect>;
pub fn cover_field(portrait: bool) -> Rect;                                       // 157.5 or 205 mm wide, 210 high
/// What a photo needs to be framed. Faces: x, y, w, h from 0 to 1.
pub struct Shot { pub id: Uuid, pub width: u32, pub height: u32, pub middle: f32, pub faces: Vec<[f32; 4]>, pub weight: f32 }
pub struct Framed { pub crop: Crop, /** 0..1 of the photo cut away */ pub lost: f32, /** faces not whole */ pub harmed: usize, pub dpi: f32 }
pub fn frame(shot: &Shot, field: Rect) -> Framed;
/// Which photo into which field, and what it costs; the least cost wins.
pub fn arrange(shots: &[Shot], cut: Cut) -> (Vec<usize>, f32);
```
Ein Gesicht gilt als ganz, wenn der Kasten samt 45 % seiner Höhe darüber und 20 % darunter, 25 % seiner Breite seitlich im Ausschnitt liegt; was am Fotorand selbst endet, zählt als vorhanden. Passen nicht alle, zählen die größten. Ohne Gesichter bestimmt `middle` die Höhe. Ein Gesicht in den oberen 10 mm des Blatts kostet etwas, ein angeschnittenes sehr viel, Verlust und grobe Auflösung dazwischen.

- [ ] **Step 1: Failing tests:** Felder decken 297 × 168 mm bis auf die 1,2-mm-Fugen, überlappen nie, Spiegelbilder sind spiegelgleich; Anteile 60:40, 62:38, 67:33. `frame`: Gesicht am oberen Rand, zwei Gesichter weit auseinander, Selfie mit Gesicht über 80 % der Höhe, Kästen teilweise außerhalb des Fotos, NaN, 1 × 1. `arrange`: zwei Hochformate nehmen `Halves`, quer und hoch `WideLeft`/`WideRight`, das schwerste Foto bekommt das größte Feld, wenn kein Gesicht darunter leidet; ein Selfie kommt nicht in ein schmales Feld, wenn ein breites frei ist.
- [ ] **Step 2:** FAIL sehen, umsetzen, PASS. Commit `Fit photos into the sheets without cutting faces`

### Task 3: Auswahl und Verteilung

**Files:** Create `crates/core-book/src/calendar/{shortlist,plan}.rs` mit Tests.

**Interfaces – Consumes:** Task 2, `Measured`, `Judgement`, `Shows`, `LocalTime`. **Produces:**
```rust
/// A photo Base offers; nothing of it was read from its file.
pub struct Offer { pub id: Uuid, pub file: PathBuf, pub taken: LocalTime, pub persons: Vec<Uuid>, pub faces: Vec<[f32; 4]>, pub people: u32, pub shows: Option<Shows> }
/// The twelve months from `(year, month)` on.
pub struct Wanted { pub first: (i32, u8), pub persons: Vec<Uuid> }
/// At most 25 for each of the twelve sheets, the best first.
pub fn shortlist(offers: &[Offer], wanted: &Wanted) -> [Vec<Uuid>; 12];
pub struct Known { pub offer: Offer, pub measured: Measured, pub mark: Option<Judgement> }
/// `from`: the month the photo is of, if it is another one than that of the sheet.
pub struct PlannedPhoto { pub id: Uuid, pub crop: Crop, pub from: Option<(i32, u8)> }
pub struct PlannedSheet { pub cut: Cut, pub photos: Vec<PlannedPhoto>, pub spare: Vec<Uuid> }   // no photos: an empty field
pub struct Plan { pub cover: Option<Uuid>, pub sheets: [PlannedSheet; 12] }
pub fn plan(known: &[Known], lists: &[Vec<Uuid>; 12], wanted: &Wanted) -> Plan;
```
Reihenfolge und Regeln: Spec, „Auswahl der Fotos“ und „Die Blätter“. Das Jahr verteilt `plan` in einem Durchgang mit anschließendem Verbessern durch Tauschen, bis nichts mehr besser wird, höchstens 200 Runden; bei Gleichstand entscheidet die Kennung. Vorauswahl eines leeren Monats aus den Nachbarn ±1, dann ±2.

- [ ] **Step 1: Failing tests** mit erfundenen Angeboten: 40.000 Angebote in höchstens 2 s; ein Ausflug mit 300 Fotos an einem Tag lässt den anderen Tagen Platz; gewählte Personen zuerst, jede mit genug Fotos auf mindestens drei Blättern, die nicht alle benachbart sind; kein Foto doppelt, auch nicht auf dem Deckblatt; von einer Serie nur eines; keine zwei gleichen oder gespiegelten Zuschnitte hintereinander; höchstens zweimal vier; bei reichem Vorrat 1, 2 und 3 Fotos je 3- bis 5-mal; Fotos eines Blatts aus einem Jahr, wenn es geht; leerer Monat nimmt den Nachbarn und nennt ihn; ein einziges Foto gibt ein Blatt oder Deckblatt und sonst leere Felder; die Reihenfolge der Eingabe ändert nichts.
- [ ] **Step 2:** FAIL sehen, umsetzen, PASS. Commit `Choose the photos of a year`

### Task 4: Blätter und PDF

**Files:** Create `crates/core-book/src/calendar/{book,strip,colour,render}.rs` mit Tests, `crates/core-book/src/typst/kalender.typ`, `crates/core-book/fonts/{Lato-Regular.ttf,Lato-Bold.ttf,OFL-Lato.txt}` (aus der Veröffentlichung von Google Fonts, Quelle und Prüfsummen in den Bericht); Modify `render.rs`, `render/{world,fonts}.rs` (Vorlage und Schriften als Angabe, für Bücher dieselben Bytes wie bisher).

**Interfaces – Produces:**
```rust
pub struct Calendar { pub version: u32, pub id: Uuid, pub first: (i32, u8), pub title: String, pub below: String, pub cover: CoverSheet, pub sheets: Vec<MonthSheet>, pub photos: BTreeMap<Uuid, CalendarPhoto>, pub holidays: Holidays, pub own: Vec<OwnDay>, pub hidden: BTreeSet<Uuid> }
pub struct CoverSheet { pub photo: Option<Uuid>, pub colour: [u8; 3] }
pub struct MonthSheet { pub cut: Cut, pub photos: Vec<Option<Uuid>>, pub colour: [u8; 3], pub from: Vec<Option<(i32, u8)>> }
pub struct CalendarPhoto { pub taken: Option<LocalTime>, pub width: u32, pub height: u32, pub middle: f32, pub faces: Vec<[f32; 4]>, pub weight: f32, pub crop: Option<Crop>, /** sheets it was shortlisted for */ pub months: Vec<usize>, pub tones: Vec<[u8; 3]> }   // crop: only that of the user
pub enum Page { Cover, Month(usize) }
pub fn calendar_pdf(calendar: &Calendar, dir: &Path, purpose: Purpose) -> Result<Vec<u8>, BookError>;
pub fn calendar_page(calendar: &Calendar, dir: &Path, page: Page, dpi: f32) -> Result<Vec<u8>, BookError>;  // JPEG
pub fn page_key(calendar: &Calendar, page: Page) -> String;
/// Where what lies on the page, in mm, for the page of Base.
pub fn page_fields(calendar: &Calendar, page: Page) -> Vec<(Rect, Option<Uuid>)>;
/// Entries that found no room, by sheet; and photos below 150 dpi.
pub fn no_room(calendar: &Calendar) -> Vec<(usize, DayEntry)>;
pub fn coarse(calendar: &Calendar) -> Vec<(Page, u32)>;
pub fn tones(copy: &Path) -> Result<Vec<[u8; 3]>, BookError>;                      // up to 4, the strongest first
```
Farbe: Helligkeit 24 %, Sättigung höchstens 42 %, die nächste kräftige, wenn der Ton zum Vorgänger weniger als 25° Abstand hat; ohne Farbe Anthrazit `#2b2e33`. Leiste: erst eine Zeile Eintragungen, dann zwei kleinere (bis 3,4 mm), dann `no_room`. Titel über den Jahreswechsel „2027/28“. Samstage fett, Punkt unter markierten Tagen.

- [ ] **Step 1: Failing tests:** alle Fotobuch-Prüfwerte unverändert; 13 Seiten, A4, mit Beschnitt 303 × 216 mm; gleiche Eingabe, gleiche Bytes; jede Seite im Bild gegen gezeichnete Fotos (Farbe an den Feldern, Leiste an ihrem Platz); 28 bis 31 Tage bleiben im 8-mm-Rand; acht Einträge und ein 60-Zeichen-Name laufen nicht über, was fehlt, steht in `no_room`; Emoji wird ausgelassen, kyrillisch ist sichtbar oder in `no_room` genannt; Kontrast für 1.000 gewürfelte Farben ≥ 4,5; leeres Feld ist im Druck die Farbe der Leiste; `page_key` ändert sich nur für das betroffene Blatt.
- [ ] **Step 2:** FAIL sehen, umsetzen, PASS. Commit `Set the sheets of a calendar`

### Task 5: Lauf und Werkzeug, Probe, Halt

**Files:** Create `crates/core-book/src/calendar/make.rs` mit Tests, `tools/book-cli/src/calendar.rs`; Modify `tools/book-cli/{Cargo.toml,src/cli.rs,src/main.rs,tests/cli.rs}`, `picture.rs`, `model.rs` (nur Sichtbarkeit), `docs/KOMMANDOZEILE.md`.

**Interfaces – Consumes:** `copy_all`, `judge_all`, `Run`, `Halt`, `Done`. **Produces:**
```rust
pub struct CalendarOrder { pub first: (i32, u8), pub title: String, pub below: String, pub persons: Vec<Uuid>, pub holidays: Holidays }
/// Copies the shortlist into `dir`/photos, measures, judges, plans. Goes on from `done` after a `Halt`.
pub fn produce_calendar(order: &CalendarOrder, own: &[OwnDay], offers: &[Offer], dir: &Path, judge: Option<&dyn Judge>, done: &mut Done, run: &Run) -> Result<(Calendar, Vec<String>), Halt>;
/// Deletes the copies nobody can choose any more: at most 8 per month stay beside those on the sheets.
pub fn tidy_copies(calendar: &mut Calendar, dir: &Path) -> Result<(), BookError>;
```
`book-cli calendar <ORDNER> --faces <auraface.onnx> --begin 2028-01 --land bayern [--days <json>] [--person <n>]… [--plain] -o <PDF>`: liest den Ordner nur, sucht Gesichter mit `face-prints`, legt sie mit `photo_library::sort_out` zu nummerierten Gruppen zusammen und nennt sie mit ihrer Größe.

- [ ] **Step 1: Failing tests:** unlesbares Foto, verschwundene Datei, Anhalten in jeder Stufe und Fortsetzen ohne doppelte Arbeit, Modell weg, ohne Modell; nach `tidy_copies` ist jedes Foto des Kalenders da; höchstens 150 Fragen an ein gespieltes Modell. Werkzeug mit gezeichneten Fotos, Hilfe und Fehler deutsch.
- [ ] **Step 2:** FAIL sehen, umsetzen, PASS; Workspace-Tests, clippy, fmt. Commit `Make a whole calendar from a folder`
- [ ] **Step 3 (Steuernder):** Probe mit den Kopien aus `probe-personen` (Aufnahmezeiten aus `test.json` in weitere Kopien schreiben), mit Modell und ohne, Beginn Januar und Juli. Jedes Blatt ansehen: Gesichter ganz, Abwechslung, Farben, Lesbarkeit; Zeit und Speicher messen; Gewichte nachstellen.
- [ ] **Step 4: Halt.** PDF nach `~/Schreibtisch/Kalender-Probe`; der Nutzer sieht es an.

---

## Teil 2: Kalender in Base

### Task 6: Speicher, Geburtstage, Konto

**Files:** Create `crates/core-book/src/calendar/{store,own_days}.rs` mit Tests, `apps/base/src-tauri/src/calendars.rs`, `apps/base/src-tauri/src/calendars/accounts.rs`; Modify `store.rs` (gemeinsame Hilfen sichtbar machen), `account.rs` und seine Zähler, `main.rs`.

**Interfaces – Produces:**
```rust
pub struct Calendars { /* folder `calendars` */ }
impl Calendars {
    pub fn at(data_dir: &Path) -> Calendars;                       // clears what a crash left
    pub fn list(&self, owner: Option<Uuid>) -> Vec<CalendarEntry>;
    pub fn create(&self, owner: Option<Uuid>, asked: &Asked) -> Result<Uuid, StoreError>;
    pub fn state(&self, id: Uuid) -> Result<CalendarState, StoreError>;
    /// Also stores it as the proposal, which no edit changes.
    pub fn finish(&self, id: Uuid, calendar: &Calendar, remarks: Vec<String>) -> Result<(), StoreError>;
    pub fn calendar(&self, id: Uuid) -> Result<Calendar, StoreError>;
    pub fn change<T>(&self, id: Uuid, change: impl FnOnce(&mut Calendar) -> Result<T, StoreError>) -> Result<T, StoreError>;
    pub fn delete(&self, id: Uuid) -> Result<(), StoreError>;
    pub fn claim(&self, user: Uuid) -> Result<usize, StoreError>;  // also the days and the Land
    pub fn delete_of(&self, user: Uuid) -> Result<usize, StoreError>;
    pub fn preset(&self, owner: Option<Uuid>) -> Result<Preset, StoreError>;     // own days, holidays, last choices
    pub fn set_preset(&self, owner: Option<Uuid>, preset: &Preset) -> Result<(), StoreError>;
}
/// What the form asked for, so that "Neu erstellen …" can fill it again.
pub struct Asked { pub order: CalendarOrder, pub period: Period, pub sources: Sources }
pub enum Period { Months(u32), All, Years(i32, i32) }              // Months counts back from today
pub struct Sources { pub tours: bool, pub folders: Option<Vec<Uuid>> }   // None: all
```
Beim Übernehmen in ein Konto, das schon eine Liste hat, werden die Tage vereinigt, gleiche (Text, Tag, Art) nur einmal. Eine unlesbare Liste wird nie überschrieben, sondern gemeldet.

- [ ] **Step 1: Failing tests:** wie die des Buchspeichers (Absturz beim Schreiben, fremdes Konto, neuere und kaputte Datei bleibt liegen); Bücher sehen Kalender nicht und umgekehrt; Übernehmen und Entfernen samt Liste; die Zahl der Kalender und Geburtstage in den Kontofragen; Name 80 Zeichen, leer, Leerzeichen, 30. Februar abgelehnt.
- [ ] **Step 2:** FAIL sehen, umsetzen, PASS. Commit `Keep calendars and birthdays for their account`

### Task 7: Fotos anbieten, Lauf, Befehle

**Files:** Create `apps/base/src-tauri/src/library/offers.rs`, `apps/base/src-tauri/src/calendars/{commands,job,forms,pages,pdf}.rs` mit Tests; Modify `books.rs` (gemeinsamer Platz für den einen Lauf), `books/pdf.rs` (gemeinsames Schreiben), `main.rs`, `photo_labels/job.rs`.

**Interfaces – Produces:**
```rust
impl Photos { /** Those with a date in the period, each content once; faces and sure persons from `Who`. `busy` if the account changed. */
    pub fn offers(&self, app: &App, sources: &Sources, period: &Period, zone: &TimeZone, now_ms: i64) -> CommandResult<Offers>; }
pub struct Offers { pub photos: Vec<Offer>, pub away: Vec<Uuid>, pub unlabelled: usize }   // away: folders not connected
```
Befehle: `calendar_check(asked) -> { photos, with_people, thin: Vec<(u8, usize)>, unlabelled, away, models }`, `calendar_create`, `calendar_cancel`, `calendar_resume(id, plain)`, `calendar_open(id)` (Blätter mit Schlüssel, Feldern, Hinweisen, Eintragungen, „aus Juni 2026“), `calendar_pdf(id, print, path)`, `calendar_delete`, `calendars_overview`, `calendar_preset`, `calendar_set_preset`, `calendar_take_days(id)`, `calendar_set_days(id, holidays, hidden)`. Ereignisse `calendars:changed`, `calendars:progress`. Schema `calendar://localhost/<id>/{page/<n>?k=&w=,photo/<id>[?thumb]}`, `no-store`, fremd ist 404. Vor dem Kopieren prüft der Lauf den Platz auf der Platte (1,5 GB frei).

- [ ] **Step 1: Failing tests:** „letzte 12 Monate“ am 29. Februar und über Zeitumstellung; Foto in Tour und Ordner einmal; unsichere Personen zählen nicht; Ordner weg wird genannt; Buch läuft → `book_busy`, Kalender läuft → Einordnen wartet; Kontowechsel mitten im Lauf hält an und zeigt nichts; Beenden und Fortsetzen; `Debug` und Fehler ohne Pfade, Namen, Geburtstage; Adressen eines anderen Kontos 404; PDF nicht in den Datenordner.
- [ ] **Step 2:** FAIL sehen, umsetzen, PASS. Commit `Make calendars in the background`

### Task 8: Formular, Geburtstage, Ansehen, Halt

**Files:** Create `apps/base/ui/src/{calendar-new,calendar-logic,calendar-days,calendar-view,calendar-pages}.ts`, `apps/base/ui/tests/{calendar-logic,calendar-days}.test.mjs`; Modify `index.html`, `books-view.ts` (gemeinsame Liste), `book-pdf.ts`, `book-settings.ts`, `account-logic.ts`, `api.ts`, `main.ts`, `i18n`, `style.css`.

„Neuer Kalender“ neben „Neues Buch“, eine Liste für beide mit Bild und Art; Formular und Vorgaben wie in der Spec, die Zeile unten rechnet nach jeder Änderung neu; Geburtstage als kleine Tabelle in einem Dialog, mit Vorschlägen aus den Namen bekannter Personen, auch unter Einstellungen → Kreativ; Lauf mit Fortschritt; der offene Kalender an Stelle der Karte, geblättert wie ein Buch; Hinweise am Blatt; „Geburtstage haben sich geändert“ mit „Übernehmen“; Bundesland, Haken und Ausblenden am Kalender; PDF; „Neu erstellen …“; Löschen mit Rückfrage.

- [ ] **Step 1: Failing tests:** Einzahl und Mehrzahl aller Texte; Beginn-Vorgabe im Dezember und Januar; dünne Monate; Prüfung eines Geburtstags; späte Antworten und Kontowechsel verworfen; Reihenfolge der gemeinsamen Liste.
- [ ] **Step 2:** FAIL sehen, umsetzen; Tastatur und Vorlesen wie beim Buch. Seitentests, Typecheck, Build. Commit `Show calendars beside the books`
- [ ] **Step 3 (Steuernder):** Release-Build im echten Fenster mit gezeichneten Fotos, Prüfung von Teil 2, Prüfliste. **Halt: Der Nutzer macht einen Kalender aus seinen Fotos.** Vorher sagen: Ändern kommt in Teil 3.

---

## Teil 3: Ändern und Kopieren

### Task 9: Änderungen im Kern

**Files:** Create `crates/core-book/src/calendar/edit.rs` mit Tests, `apps/base/src-tauri/src/calendars/edit.rs`; Modify `calendar/store.rs`, `calendars/commands.rs`.

**Interfaces – Produces:**
```rust
pub enum CalendarEdit {
    Title(String), Below(String), CoverPhoto(Uuid),
    /// Two that are both in the calendar change places.
    Photo { sheet: usize, field: usize, with: Uuid },
    LeaveOut { sheet: usize, field: usize },
    Crop { photo: Uuid, crop: Option<Crop> },
    /// New fields are filled from the photos kept for this month.
    Count { sheet: usize, count: usize },
    NextCut { sheet: usize }, NextColour { page: Page },
    AsProposed { page: Page },
}
pub fn apply_calendar(calendar: &mut Calendar, proposed: &Calendar, edit: CalendarEdit) -> Result<(), CalendarEditError>;
impl Calendars {
    /// Kept with the 50 states before; `undo` is `None` if there is none.
    pub fn edit(&self, id: Uuid, edit: CalendarEdit) -> Result<Calendar, StoreError>;
    pub fn undo(&self, id: Uuid) -> Result<Option<Calendar>, StoreError>;
    pub fn add_photo(&self, id: Uuid, offer: &Offer) -> Result<(), StoreError>;    // makes the copy first
    pub fn copy(&self, id: Uuid, title: String) -> Result<Uuid, StoreError>;       // photos as hard links, else copied
}
```
Befehle: `calendar_edit`, `calendar_undo`, `calendar_copy`, `calendar_candidates(id, sheet)`; ein Foto aus der Suche liest `calendar_edit` selbst ein (`calendar_photo_gone`, wenn die Datei fehlt). Nach jeder Änderung an Fotos wählt `arrange` die Verteilung neu, der Ausschnitt des Nutzers bleibt am Foto. Auch „Übernehmen“, Bundesland und Ausblenden gehen in die Schritte ein.

- [ ] **Step 1: Failing tests:** 2.000 zufällige Folgen von Änderungen: nie ein Foto doppelt, Zahl der Felder stimmt, jedes Foto hat eine Kopie, alles einzeln zurück ergibt den Anfang; „wie vorgeschlagen“ mit inzwischen getauschtem Foto; letztes Foto weglassen lässt ein leeres Feld; Absturz zwischen Verlauf und Kalender verliert höchstens den letzten Schritt; Kopie ist unabhängig, auch nach Löschen des Originals; Fotos im Verlauf werden erst gelöscht, wenn kein Schritt sie mehr braucht.
- [ ] **Step 2:** FAIL sehen, umsetzen, PASS. Commit `Change a calendar and take it back step by step`

### Task 10: Ändern in der Oberfläche

**Files:** Create `apps/base/ui/src/{calendar-edit,calendar-edit-logic,calendar-photo}.ts`, `apps/base/ui/tests/calendar-edit-logic.test.mjs`; Modify `book-spots.ts` und `book-edit-photo.ts` (nur, was beide nutzen), `calendar-view.ts`, `index.html`, `api.ts`, `i18n`, `style.css`.

Wie in der Spec unter „Einen Kalender ändern“: anklicken, links die Knöpfe; „Anderes Foto“ mit Vorauswahl, Monat und Suche über alles; „Ausschnitt schieben“; „1 2 3 4“, „Andere Aufteilung“, „Andere Farbe“, „Blatt wie vorgeschlagen“, „Rückgängig“ (auch `Strg+Z` außerhalb von Textfeldern), „Kopieren“. Auf leeren Feldern „Foto wählen“.

- [ ] **Step 1: Failing tests:** welche Knöpfe wann da sind; Änderungen nacheinander gespeichert, schnelle Klicks gehen nicht verloren; gehaltene Taste ändert nur einmal; späte Antworten nach Blättern, Schließen und Kontowechsel; Suche mit Namen; Fokus nach jeder Änderung.
- [ ] **Step 2:** FAIL sehen, umsetzen. Seitentests, Typecheck, Build. Commit `Exchange photos and sheets of a calendar`

### Task 11: Selbsttest, Doku, Prüfung, Halt

**Files:** Create `apps/base/src-tauri/src/calendar_selftest.rs`, `apps/base/ui/src/calendar-selftest.ts`; Modify `docs/{BASE,SERVER,ENTWICKELN,DATENQUELLEN}.md`, „Über ZeroGrid“, `README.md` (höchstens ein Halbsatz).

- [ ] **Step 1:** `OUTDOOR_SELFTEST_CALENDAR=1` mit gezeichneten Fotos, gespieltem Modell und echten Maus- und Tastatureingaben: Geburtstag eintragen, erstellen, blättern, Foto tauschen (Vorauswahl und Suche), Ausschnitt, Zahl, Aufteilung, Farbe, Rückgängig, Blatt wie vorgeschlagen, kopieren, PDF, Neustart; am Ende sind Fotoordner und Touren unverändert und kein Netz benutzt.
- [ ] **Step 2:** Doku: Abschnitt „Fotokalender“, Backup um `calendars/`, Lato, Konto, Selbsttest.
- [ ] **Step 3:** Alle Prüfungen: Workspace ohne Sky, fmt, clippy (auch mit der neuesten stabilen Version, die GitHub nimmt), Seitentests, Selbsttests CALENDAR, BOOKS, PEOPLE, LIBRARY, PHOTOS, TOURS, ACCOUNTS.
- [ ] **Step 4 (Steuernder):** Gesamtprüfung des Branches, eine Runde Nachbesserung, Selbsttests auf dem Release-Build.
- [ ] **Step 5: Halt.** Prüfliste für den Nutzer, darin ein Probedruck auf A4. Danach fragen wegen GitHub und die Ordner `probe-personen` und `sdd-tmp` löschen.
