# Longboard Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Longboard becomes a sport for tours and a routing profile in Base and Trail, and the user's old "Rad" tours can be re-tagged once.

**Architecture:** `Activity::Longboard` and `Profile::Longboard` are new enum variants in the shared Rust core; both behave like their bike counterparts except for the routing defaults and speed. The UIs of Base (TypeScript) and Trail (Swift) only add the entry to their lists. The re-tag is a core function behind a small example program, run once by hand.

**Tech Stack:** Rust workspace (`core-track`, `core-routing`, `core-app`, `core-gpx`, `core-ffi`), Valhalla 0.7.6 behind the `valhalla` feature, TypeScript (Base UI, pnpm), Swift (Trail, builds only on a Mac).

**Spec:** `docs/superpowers/specs/2026-12-10-longboard-design.md`

## Global Constraints

- Stored and transferred name of both the sport and the profile: `longboard`. Shown name: „Longboard“.
- No database schema change, no migration.
- Profile: Valhalla `bicycle`, `bicycle_type: road`, defaults `use_hills` 0.0, `use_roads` 0.2, `avoid_bad_surfaces` 1.0, fixed `cycling_speed` 15 (km/h). Colour `#7cb342`.
- Everything not named here: like `Activity::Bike` / like the bike profiles.
- Sport order: Rad, Longboard, MTB, Wandern, Skitour, Sonstiges (Trail keeps "other" first). Profile order: hike, mtb, trekking, road_bike, longboard, car, manual.
- The re-tag never touches entries of another account, flights, rests or sections of another sport, and goes through the normal change path so sync carries it.
- Code comments and commit messages in English, UI texts in German. Work on branch `feature/longboard`; do not push.
- Rust checks: `cargo test --workspace` and `cargo clippy --workspace --all-targets` must stay clean.

## Review Focus

1. A tour with sections of several sports (Rad + Wandern + rest): the re-tag changes only the Rad sections; the tour's own sport changes only if it was Rad.
2. Re-tag run a second time, or signed out: changes nothing and says so instead of failing.
3. Two points joined only by a gravel track: the profile must still find a route or the fallback of the spec (`hybrid`) applies (Task 2, step 6).
4. A longboard tour exported as GPX and imported again is still Longboard.
5. An override outside 0..1 for a Longboard route is refused like for the bikes.

---

### Task 1: Sport `Longboard` in the core

**Files:**
- Modify: `crates/core-track/src/model.rs` (enum, `ALL` → 7, `TOURS` → 6, `as_str`, `location_interval_ms`)
- Modify: `crates/core-track/src/params.rs:54` (same values as `Bike`)
- Modify: `crates/core-gpx/src/read.rs:259` (type names)
- Modify: `crates/core-app/src/package.rs:331` (`activity_label` → "Longboard")
- Modify: `crates/core-ffi/src/track.rs:43,301,416` (doc comments list the names)
- Test: unit tests beside each, `crates/core-app/tests/sync_store.rs`, `crates/core-app/tests/package.rs`

**Interfaces:**
- Produces: `core_track::Activity::Longboard`, `as_str() == "longboard"`, placed after `Bike` in `ALL` and `TOURS`.

- [ ] **Step 1: Failing tests**

```rust
// core-track model.rs
#[test]
fn longboard_has_a_stable_name_and_follows_bike() {
    assert_eq!(Activity::Longboard.as_str(), "longboard");
    assert_eq!("longboard".parse::<Activity>().unwrap(), Activity::Longboard);
    assert_eq!(Activity::TOURS[1], Activity::Longboard);
    assert_eq!(Activity::Longboard.location_interval_ms(), 1000);
}
// core-track params.rs: the parameters of Longboard equal those of Bike.
// core-gpx read.rs: <type> "longboard", "Longboarding", "skateboard", "skateboarding" → Some(Activity::Longboard)
//   (follow the existing test of the bike names, including its case handling).
// core-gpx: writing a track with Activity::Longboard and reading it back keeps Longboard (Review Focus 4).
// core-app tests/sync_store.rs: a track with Activity::Longboard, in the track and in one section,
//   survives the same round trip the existing bike test makes.
// core-app tests/package.rs: the export of a Longboard tour names it "Longboard".
```

- [ ] **Step 2:** `cargo test -p core-track -p core-gpx -p core-app longboard` → fails to compile (no variant).
- [ ] **Step 3:** Add the variant; let the compiler's non-exhaustive `match` errors across the workspace (`cargo check --workspace --all-targets`) find every remaining place and treat each like `Bike`.
- [ ] **Step 4:** `cargo test --workspace` → all pass.
- [ ] **Step 5:** Commit "Add Longboard as a sport".

### Task 2: Routing profile `Longboard`

**Files:**
- Modify: `crates/core-routing/src/model.rs` (enum, `color`, `ALL` → 7, `as_str`, `options`)
- Modify: `crates/core-routing/src/valhalla_api.rs:14-50` (`VALHALLA_PROFILES` → 6, `costing_parts`)
- Modify: `crates/core-routing/src/valhalla_router.rs:29-32` (comment: Longboard shares the bicycle reach)
- Modify: `crates/core-app/src/guide/hints.rs:54` (bike class), `crates/core-app/src/routes.rs:286` (`activity_of`)
- Test: unit tests in those files, `crates/core-routing/tests/valhalla.rs`

**Interfaces:**
- Consumes: `Activity::Longboard` (Task 1).
- Produces: `core_routing::Profile::Longboard`, `as_str() == "longboard"`, `color() == "#7cb342"`; `ALL` in the order `RoadBike, Trekking, Mtb, Longboard, Hike, Car, Manual` (the order shown to the user is set by the UIs, see Global Constraints).

- [ ] **Step 1: Failing tests**

```rust
// valhalla_api.rs
#[test]
fn longboard_is_a_slow_road_bicycle_that_avoids_hills_and_bad_surfaces() {
    let mut request = request();
    request.profile = Profile::Longboard;
    let json: Value = serde_json::from_str(&costing_json(&request).unwrap()).unwrap();
    let options = &json["costing_options"]["bicycle"];
    assert_eq!(json["costing"], "bicycle");
    assert_eq!(options["bicycle_type"], "road");
    assert_eq!(options["use_hills"], 0.0);
    assert_eq!(options["use_roads"], 0.2);
    assert_eq!(options["avoid_bad_surfaces"], 1.0);
    assert_eq!(options["cycling_speed"], 15.0);
}
#[test]
fn longboard_takes_overrides_and_refuses_values_out_of_range() {
    // use_hills = Some(0.4) appears in the JSON; use_hills = Some(2.0) → RoutingError::InvalidOption.
}
#[test]
fn only_longboard_sets_a_cycling_speed() {
    // For RoadBike, Trekking and Mtb the key "cycling_speed" is absent.
}
// model.rs: "longboard" parses to Profile::Longboard; its options are the three shares with
//   defaults 0.0 / 0.2 / 1.0; color "#7cb342".
// routes.rs: activity_of(Profile::Longboard) == Some(Activity::Longboard).
// hints.rs: HintParams::for_profile(Profile::Longboard) == HintParams::for_profile(Profile::RoadBike).
```

- [ ] **Step 2:** Run them → compile failure.
- [ ] **Step 3:** Implement. `cycling_speed` is not an `OptionSpec` (no control): `costing_parts` inserts it for `Profile::Longboard` only, from a constant `LONGBOARD_SPEED_KMH: f64 = 15.0` in `model.rs`.
- [ ] **Step 4:** `cargo test --workspace` → pass.
- [ ] **Step 5:** In `crates/core-routing/tests/valhalla.rs` (real fixture region, feature `valhalla`), add a test beside the existing bike route test: a Longboard route between the same two points is found, and its `duration_s` is within 25 % of `distance_m / (15 / 3.6)`.
- [ ] **Step 6: Check the defaults on a real region.** With a region installed under the Base data directory, compute 3–4 routes of 3–15 km with `Profile::Longboard` and `Profile::RoadBike` (a throwaway example or test, not committed), at least one whose direct line crosses a hill and one where a gravel track is the shortcut. Expected: Longboard has no more ascent than RoadBike and avoids the gravel where asphalt exists. If a pair of points gets `no route` only for Longboard, switch `bicycle_type` to `hybrid`, keep the other values, adjust the test of step 1 and note the change and the measured routes in the spec under „Prüfung der Vorgaben“.
- [ ] **Step 7:** Commit "Add the Longboard routing profile".

### Task 3: One-time re-tag

**Files:**
- Modify: `crates/core-app/src/app.rs` (next to `set_track_activity`), export `Retagged` in `crates/core-app/src/lib.rs`
- Create: `crates/core-app/examples/retag_activity.rs`
- Test: `crates/core-app/tests/app.rs`

**Interfaces:**
- Produces:

```rust
pub struct Retagged { pub id: Uuid, pub name: String, /// Sections changed.
                      pub sections: usize, /// Whether the tour's own sport changed.
                      pub track: bool }
impl App {
    /// Changes `from` to `to` in every finished tour the current account sees: in each
    /// section that has `from` and in the tour if it has `from`. Rests, other sports,
    /// flights and a running recording are left alone. With `apply == false` only lists.
    pub fn retag_activity(&self, from: Activity, to: Activity, apply: bool)
        -> Result<Vec<Retagged>, AppError>;
}
```

- [ ] **Step 1: Failing tests** in `tests/app.rs`:

```rust
// retag_changes_only_sections_of_that_sport: tour with sections [Bike, Hike, rest, Bike], tour sport Bike
//   → after retag(Bike, Longboard, true): [Longboard, Hike, rest, Longboard], tour Longboard,
//   returned Retagged { sections: 2, track: true }.
// retag_keeps_the_sport_of_a_tour_that_is_not_from: tour sport Hike with one Bike section
//   → section Longboard, tour still Hike, track: false.
// retag_without_apply_changes_nothing_but_lists_the_same.
// retag_twice_finds_nothing_the_second_time: second call returns an empty list.
// retag_leaves_other_accounts_and_flights: a Bike tour of another owner and a flight stay as they are
//   (set up as the existing account tests in tests/accounts.rs do).
// retag_signed_out_returns_an_empty_list.
// retag_recomputes_statistics_and_marks_the_tour_changed: the tour is offered to sync again
//   (assert the same way tests/sync_store.rs asserts a change after set_track_activity).
// retag_refuses_flight_as_from_or_to: AppError::FlightActivity.
```

- [ ] **Step 2:** Run → compile failure.
- [ ] **Step 3:** Implement with the storage calls `set_track_activity` uses (`set_segment_activity`, the track's own activity, `store_stats`, `changed_locally`); it must not call `set_track_activity`, which overwrites sections of other sports.
- [ ] **Step 4:** Example `retag_activity`: `cargo run -p core-app --example retag_activity -- <database file> <from> <to> [--apply]`. Opens the app like `examples/long_route.rs`, prints the signed-in account (from `App::accounts()`), one line per tour (name, sections changed, tour changed) and the total; without `--apply` it ends with "Probelauf – nichts geändert". The header comment says: close Base first, back up the data directory first.
- [ ] **Step 5:** `cargo test -p core-app retag` and `cargo clippy --workspace --all-targets` → clean.
- [ ] **Step 6:** Commit "Add a one-time re-tag of a sport".

### Task 4: Base

**Files:**
- Modify: `apps/base/ui/src/api.ts:5-6,405`, `apps/base/ui/src/i18n/de.ts` (`activity.longboard`, `route.profile.longboard`: "Longboard"), `apps/base/ui/src/route.ts:42-43` (`ORDER`, `BIKES`), `apps/base/ui/src/profile-colors.ts`
- Check: every `Record<Activity, …>` / `Record<Profile, …>` and `switch` the type checker reports (track colours, legend, filters); `apps/base/src-tauri/src/*.rs` for matches on the two enums
- Test: the self-tests in `apps/base/ui/src/` that list sports or profiles

- [ ] **Step 1:** Extend the existing self-test that picks a tour kind (`flight-selftest.ts:816` region) so it also chooses `longboard` and finds a Longboard tour, and the route self-test so it expects `longboard` in the profile list between `road_bike` and `car` with the three bike controls. Real mouse events, as the other self-tests do.
- [ ] **Step 2:** Add the entries; `ACTIVITIES` becomes `["bike", "longboard", "mtb", "hike", "ski_tour", "other"]`. Where a colour per sport exists, Longboard gets `#7cb342`.
- [ ] **Step 3:** `(cd apps/base/ui && pnpm build)` → no type error; run the UI's test command from `package.json`; `cargo test -p zerogrid-base` → pass.
- [ ] **Step 4:** Start Base against a copy of the data directory and run the self-tests; expected all green.
- [ ] **Step 5:** Commit "Offer Longboard in Base".

### Task 5: Trail

**Files:**
- Modify: `apps/trail/ZeroGridTrail/Recording/RecordingController.swift:8-17` (`all` = `["other", "bike", "longboard", "mtb", "hike", "ski_tour"]`, name "Longboard")
- Modify: `apps/trail/ZeroGridTrail/Location/LocationService.swift:116,151` (`.fitness` for longboard)
- Modify: `apps/trail/ZeroGridTrail/Plan/PlanController.swift:15-24` (`profileOrder`, name "Longboard")
- Check: other `switch`es over these strings in `apps/trail/ZeroGridTrail` (`grep -rn '"mtb"'`)
- Test: `apps/trail/ZeroGridTrailTests/RecordingControllerTests.swift`, `apps/trail/ZeroGridTrailUITests/RecordingUITests.swift:130`

- [ ] **Step 1:** Tests: `RecordingController.name(startedMs:activity: "longboard")` ends in "Longboard"; add `"longboard"` to the activity loop of `RecordingUITests`; a plan UI test chooses the profile "Longboard".
- [ ] **Step 2:** Make the changes.
- [ ] **Step 3:** This cannot be compiled on Linux. Note in the commit message and in the hand-over that `apps/trail/scripts/build-core.sh` and `apps/trail/scripts/test.sh` must run on the Mac; do not claim the Swift tests pass.
- [ ] **Step 4:** Commit "Offer Longboard in Trail (untested, needs the Mac build)".

### Task 6: Documentation and roll-out

**Files:**
- Modify: `README.md` (lists of sports and of profiles; the re-tag command under the developer commands), `docs/ALGORITHMEN.md` (routing profiles: Longboard's values and why), `PLAN.md` if it lists sports

- [ ] **Step 1:** Update the docs with the final values (after Task 2 step 6). Commit.
- [ ] **Step 2:** `cargo test --workspace`, `cargo clippy --workspace --all-targets`, `pnpm build` once more on the finished branch.
- [ ] **Step 3: Hand over to the user, in this order** (not done by an implementer alone): Mac build and tests of Trail; install the new Base and Trail; back up the Base data directory; `retag_activity … bike longboard` as dry run, show the list; after the user's okay with `--apply`; start Base, let it sync, check in Trail; the user sets the real bike tours back to Rad by hand and tests a route and a short recording.
