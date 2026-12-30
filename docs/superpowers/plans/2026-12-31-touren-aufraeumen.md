# Touren aufräumen Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Base finds recordings whose pace does not fit their sport (longboard, bike, car) and changes the sport of many tours at once.

**Architecture:** The pace of a recording and what it hints at is a pure computation in `core-track`. `core-app` runs it over the tours of the account, keeps "Stimmt so" and the longboard date in the settings, and changes many sports tour by tour with the existing `set_track_activity`. The page gets a menu in the list of tours, a small form for the ticked tours and a view "Touren prüfen" in place of the list.

**Tech Stack:** Rust 2024 (core-track, core-app, `apps/base/src-tauri`), TypeScript (`apps/base/ui`), existing crates only.

**Spec:** `docs/superpowers/specs/2026-12-30-jahresrueckblick-design.md`, section "Etappe 1: Touren aufräumen"

## Global Constraints

- No schema change, no new dependency. Settings only in the existing table, with one key per account.
- Nothing changes without a click. Deleting asks as it does today.
- Whole tours only: no recording is cut, no point is changed.
- Longboard: at least 2 km, median pace 11.5 to 16.5 km/h, 90th percentile 14 to 18.6 km/h, less than 3 m of climb per km, sport Wandern, Radfahren or Keine Angabe, begun on or after the longboard date. Without a date never.
- Bike: sport Wandern, median pace over 12 km/h, 90th percentile at most 40 km/h, less than 30 m of climb per km, no longboard, no car.
- Car: stretches of at least 2 minutes and 1 km faster than 60 km/h that fall less than 3 m per 100 m. Half of the distance or more: the whole tour. Less: a part.
- Flights, rests and a running recording are never looked at. Tours whose points are not on this computer are counted, not judged.
- No log and no error names a name, a place, a time or a path.
- Code and comments English, UI German without "du", texts in `ui/src/i18n/de.ts`. Files up to about 400 lines; `tours.ts` is larger already, so new logic goes into files of its own.
- The repository is public: test data is made up, never real tours, names, dates or places of the user.
- `zerogrid-server` in the root and `spikes/` are never added; files are added by name.
- Release builds go to `CARGO_TARGET_DIR=/mnt/data_ssd/Coding/zerogrid/touren-target-2`: the user's own Base runs from `touren-target` or `target/release`, which must neither be replaced nor stopped.
- Never open the user's live data folder; self-tests run with `OUTDOOR_DATA_DIR` and `OUTDOOR_DATA` in a throwaway folder.
- Commits end with `Co-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>`.

## Review Focus

1. A fast descent on a road bike, a day on the ski slope with lifts, and a single jump of the receiver: none of them is a car.
2. The account is changed while many sports are being changed or the check is running: nothing is changed in the other account, and its view shows nothing of the first.
3. One of the chosen tours is deleted, or its points are not here: the others are changed all the same, and Base says how many were not.
4. The same tour open in the view behind, or ticked on the map, while its sport changes: list, map, filter and statistics show the new sport without a restart.
5. A recording without times, with one point, or with times that run backwards: no suspicion, no crash, no division by zero.

---

### Task 1: What the pace of a recording hints at

**Files:**
- Create: `crates/core-track/src/pace.rs`, `crates/core-track/src/pace/tests.rs`
- Modify: `crates/core-track/src/lib.rs`

**Interfaces:**
- Consumes: `Track`, `Segment::is_rest`, `geo::haversine_m`, `Activity`.
- Produces:

```rust
/// Pace of a recording without its rests.
pub struct Pace { pub distance_m: f64, pub median_kmh: f64, pub fast_kmh: f64 /* 90th percentile */, pub climb_per_km: f64, pub car_m: f64 }
pub enum Hint { Longboard, Bike, Car, PartlyCar }   // serde snake_case, Copy
/// `None` without at least 10 windows with times.
pub fn pace(track: &Track) -> Option<Pace>;
pub fn hint(pace: &Pace, activity: Activity, longboard: bool) -> Option<Hint>;
```

How it is reckoned: for each section that is no rest, windows are closed at the first point at least 30 s after their beginning; windows of 120 s or more, or slower than 3 km/h, do not count for the percentiles. Climb: sum of rises above the last low point, each counted once it exceeds 8 m. Car: a point belongs to a car stretch if the up to 150 s before it (at least 110 s) are faster than 60 km/h on average and fall less than 3 %, and steps faster than 45 km/h make up at least half of that time (so that one jump of the receiver does not count); `car_m` is the length of all stretches of at least 1 km. Points whose time does not grow are left out. A car wins over the other hints.

- [ ] **Step 1: Write the failing tests** with a helper `ride(kmh: &[f64], minutes_each, climb_per_km)` that makes a track with a point every 5 s:
  - `a_flat_steady_ride_at_14_kmh_is_a_longboard`: Hike, Bike and Other with `longboard = true` → `Some(Longboard)`; with `false`: Hike → `Some(Bike)`, Bike and Other → `None`.
  - `a_walk_is_a_walk`: 5 km/h, Hike → `None`; `a_ride_stored_as_a_walk_is_a_bike`: 25 km/h, Hike → `Some(Bike)`, Bike → `None`.
  - `a_drive_is_a_car_whatever_the_sport`: 100 km/h for 30 min, each of `Activity::TOURS` → `Some(Car)`; `a_drive_home_is_a_part`: 120 min at 4 km/h uphill, then 4 min at 75 km/h falling 2 %, SkiTour → `Some(PartlyCar)`, `car_m` within 5 % of 5000.
  - `a_fast_descent_is_no_car`: 90 km/h falling 8 % for 5 min, Bike → `None`; `a_road_bike_at_55_kmh_on_the_flat_is_no_car`; `a_jump_of_the_receiver_is_no_car` (one point 3 km away).
  - `a_day_on_the_slope_is_no_bike`: Hike, 14 km/h median, 110 m climb per km → `None`.
  - `nothing_without_times`: no times, one point, equal times, times running backwards → `pace` is `None`.
- [ ] **Step 2: Run** `cargo test -p core-track pace` — expected: does not compile.
- [ ] **Step 3: Implement** `pace` in one pass per section (two moving indices, no search inside the loop) and `hint` with the numbers of Global Constraints as named constants.
- [ ] **Step 4: Run** `cargo test -p core-track` and `cargo clippy -p core-track --all-targets -- -D warnings` — expected: pass.
- [ ] **Step 5: Commit** "Tell from the pace of a recording what it was"

### Task 2: Check all tours, change many sports

**Files:**
- Create: `crates/core-app/src/tour_check.rs`, `crates/core-app/tests/tour_check.rs`
- Modify: `crates/core-app/src/lib.rs`, `crates/core-app/src/sync/remove.rs` (the key of a removed account goes with it)

**Interfaces:**
- Consumes: Task 1, `App::set_track_activity`, `Storage::{list_tracks, load_track, setting, set_setting, delete_setting, scope}`, `sync::points_not_here`.
- Produces:

```rust
pub struct Suspect { pub id: Uuid, pub hint: Hint, pub activity: Activity, pub distance_m: f64, pub median_kmh: f64, pub car_m: f64 }
pub struct TourCheck { pub suspects: Vec<Suspect> /* newest first */, pub longboard_since: Option<String> /* "2026-06-01" */, pub checked: u32, pub waiting: u32 }
pub struct SportsChanged { pub changed: Vec<Uuid>, pub failed: u32 }
impl App {
    pub fn check_tours(&self) -> Result<TourCheck, AppError>;
    pub fn set_longboard_since(&self, day: Option<&str>) -> Result<(), AppError>;
    pub fn tour_is_fine(&self, ids: &[Uuid]) -> Result<(), AppError>;
    pub fn set_tours_activity(&self, ids: &[Uuid], activity: Activity) -> Result<SportsChanged, AppError>;
}
```

- `check_tours` takes the app's lock tour by tour, like `refresh_tour_values`, and stops with `AppError::NotSignedIn` if the scope changed meanwhile. A tour whose sections have different sports is only looked at for a car. The day of a tour is compared in UTC.
- Setting `tour_check` (`tour_check:<user>` with an account), JSON `{"longboard_since":…,"fine":[…]}`; an unreadable value counts as empty and is not written until the user changes something. An account without its own takes over that of no account in the way of `take_over_start_value`: only if every tour on the device is the account's. `fine` keeps only tours that still exist whenever it is written.
- `set_tours_activity`: `Activity::Flight` is refused before anything changes. A tour that is gone, a flight, recording or without points counts as `failed`, the others go on; the scope is looked at before each tour, and another one ends the run with `AppError::NotSignedIn`.

- [ ] **Step 1: Write the failing tests**: `finds_each_kind_and_leaves_the_rest` (one tour of each hint, a walk, a flight, one without points: `waiting == 1`); `without_a_date_there_is_no_longboard`, `before_the_date_there_is_none`; `fine_stays_fine_after_a_restart`; `a_tour_changed_to_longboard_is_no_suspect_any_more`; `changes_many_and_counts_what_failed` (3 good, 1 deleted, 1 flight → `changed.len() == 3`, `failed == 2`, rests keep their sport); `another_account_sees_neither_suspects_nor_settings`; `removing_the_account_removes_its_setting`; `a_day_that_is_none_is_refused` ("2026-13-01").
- [ ] **Step 2: Run** `cargo test -p core-app --test tour_check` — expected: does not compile.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** `cargo test -p core-app` and clippy — expected: pass.
- [ ] **Step 5: Commit** "Look for tours with the wrong sport, and change many at once"

### Task 3: The sport of the ticked tours

**Files:**
- Create: `apps/base/src-tauri/src/tour_check.rs`, `apps/base/ui/src/tour-sports.ts`, `apps/base/ui/tests/tour-sports.test.mjs`
- Modify: `apps/base/src-tauri/src/main.rs`, `apps/base/ui/index.html`, `ui/src/api.ts`, `ui/src/tours.ts`, `ui/src/i18n/de.ts`, `ui/src/style.css`

**Interfaces:**
- Produces the commands `tours_check(account)`, `tours_longboard_since(day, account)`, `tours_fine(ids, account)`, `tours_set_activity(ids, activity, account)`, all through `blocking_job_of` (`account_changed` if another one is open), the last with `stats::refresh_in_background`; in the page `Tours.changeSports(ids: string[], activity: Activity): Promise<SportsChanged>`, which afterwards reads the list anew and loads again every changed tour that is open or on the map.

What the user sees: right of "Importieren …" a button "⋯" (`tour-list-more`, label "Mehr") with the entries **"Sportart ändern … ({count} angehakt)"** and **"Touren prüfen …"** (Task 4). The first is locked without a ticked tour in the filtered list; flights do not count. It opens a form in the way of `flight-new` below the row: "Sportart von 5 Touren", a choice of the six sports without a preset one, "Abbrechen", "Ändern". Afterwards the message line says "5 Touren sind jetzt Longboard" and, if some failed, "2 Touren ließen sich nicht ändern". While it runs, the form is locked; a change of account closes it.

- [ ] **Step 1: Write the failing page tests** for the pure parts in `tour-sports.ts`: `tickedForSport(items, ticked, fits)` leaves out flights and hidden tours; `changedLines(result, activity)` with one, many, none and failed ones.
- [ ] **Step 2: Run** `node --test apps/base/ui/tests/tour-sports.test.mjs` — expected: fail.
- [ ] **Step 3: Implement** commands, form and texts. The entry of Task 4 is not there yet.
- [ ] **Step 4: Run** all page tests, `npx tsc --noEmit`, `cargo test -p zerogrid-base`, clippy; release build; `OUTDOOR_SELFTEST_TOURS=fixtures/tours/zugspitze-mini.zip` and `OUTDOOR_SELFTEST_FLIGHTS=fixtures/flights` — expected: `"ok":true`.
- [ ] **Step 5: Commit** "Change the sport of all ticked tours at once"

### Task 4: "Touren prüfen"

**Files:**
- Create: `apps/base/ui/src/tour-check.ts` (view), `apps/base/ui/src/tour-check-logic.ts`, `apps/base/ui/tests/tour-check-logic.test.mjs`
- Modify: `apps/base/ui/index.html`, `ui/src/tours.ts`, `ui/src/i18n/de.ts`, `ui/src/style.css`

**Interfaces:**
- Consumes: Task 3. Produces `TourCheckView { open(): Promise<void>; close(): void; isOpen(): boolean; reset(): void }`.

What the user sees: the view stands in place of the list, with "‹" and the title "Touren prüfen". While Base reckons: "Touren werden geprüft …". Then up to four groups in this order, each only if it has rows (the first always, for its date):

| Group | Row says | Buttons |
|---|---|---|
| Vielleicht Longboard (n), below it "Longboard seit" with a date field | "Wandern · flach, meist 13 km/h" | "Zu Longboard ändern" |
| Vielleicht Rad (n) | "Wandern · meist 22 km/h" | "Zu Radfahren ändern" |
| Vielleicht Auto (n) | "Radfahren · 160 von 180 km schneller als 60 km/h" | "Löschen …" on the open tour, as today |
| Ein Stück mit dem Auto? (n) | "Skitour · 4 von 17 km schneller als 60 km/h" | – |

Each row is a `listRow` with name, date and distance; a click opens the tour, and its "‹" leads back to the view at the same place. Each row has "Stimmt so". Rows of the first two groups have a tick, set from the start except for longboard tours stored as Radfahren; the button names the count ("22 zu Longboard ändern") and is locked at 0. Below the groups: "Geprüft: 429 Touren" and, if there are any, "3 Touren sind noch nicht auf diesem Rechner". Nothing found: "Keine auffälligen Touren".

- After a change, "Stimmt so", a deleted tour or a new date the view reckons again; ticks the user took away stay away. A synchronisation that changes tours does the same, at most once at a time.
- An answer for another account or a closed view is dropped; `reset()` on a change of account closes the view.

- [ ] **Step 1: Write the failing page tests** for `groups(check, untouched)`, `rowFacts(suspect)`, `keepTicks(before, after)`, one and many in every text.
- [ ] **Step 2: Run them** — expected: fail.
- [ ] **Step 3: Implement** the view; `tours.ts` only opens it, tells it of changes and asks it where "‹" leads.
- [ ] **Step 4: Run** all page tests, tsc, build, and the self-tests TOURS, SHELL and FLIGHTS — expected: pass.
- [ ] **Step 5: Commit** "Show tours whose pace does not fit their sport"

### Task 5: Self-test, documentation, real recordings

**Files:**
- Create: `apps/base/src-tauri/src/tour_check_selftest.rs`, `apps/base/ui/src/tour-check-selftest.ts`
- Modify: `main.rs`, `selftest.rs`, `ui/src/diagnostics.ts`, `docs/ENTWICKELN.md`, `docs/BASE.md`

- [ ] **Step 1: Write the self-test** `OUTDOOR_SELFTEST_TOUR_CHECK=1` with real mouse and key events on made-up tours that Base creates before the window opens (3 longboard as Wandern, 1 as Radfahren, 2 bike as Wandern, 1 car, 1 partly car, 2 walks): date empty → no longboard; date set → 4 rows, 3 ticked; change → the list shows them as Longboard and the filter "Longboard" finds them; "Stimmt so" survives opening the view again; a row opens its tour and "‹" leads back; the ticked tours of the list get another sport; the statistics count the new sport. Fails when the button does nothing (try it once with the command taken out).
- [ ] **Step 2: Docs:** `docs/BASE.md` (Touren: "Touren prüfen", "Sportart mehrerer Touren"), `docs/ENTWICKELN.md` (the variable).
- [ ] **Step 3: The controller, not a subagent, tries it with the user's recordings** in a throwaway copy, imported into an empty Base. Expected: the numbers of the trial before the plan, in at most 5 seconds. Each difference is looked at before the user sees it.
- [ ] **Step 4: Run** the workspace tests without Sky, page tests, clippy, fmt, and all window self-tests on the release build — expected: pass.
- [ ] **Step 5: Commit** "Test and describe the check of tours"
- [ ] **Step 6: Halt.** Check list for the user: back up, start the new state, set the date, look at the groups, change, delete the drives, synchronise, look at Trail and the statistics. Then ask for push, PR and merge.
