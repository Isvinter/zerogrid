import test from "node:test";
import assert from "node:assert/strict";

const logic = await import("../src/tour-check-logic.ts");
const { changeText, checkedLine, ClickedAway, dateNote, dayGiven, Gone, groups, groupTitle, keepTicks, kilometres, rowFacts, speakWith, tickKey, toursKey, waitingLine } = logic;
const { de } = await import("../src/i18n/de.ts");

speakWith(
  (key, values = {}) => de[key].replace(/\{(\w+)\}/g, (_, name) => String(values[name] ?? "")),
  () => "de",
);

const suspect = (id, hint, activity = "hike", more = {}) => ({ id, hint, activity, distance_m: 12_300, median_kmh: 13.2, car_m: 0, ...more });
const none = new Set();
const byHint = (list) => list.map(({ hint, rows }) => [hint, rows.map((row) => row.suspect.id).join("")]);

test("the groups come in a fixed order, each only with rows, the first always", () => {
  assert.deepEqual(byHint(groups({ suspects: [] }, none)), [["longboard", ""]]);
  const suspects = [suspect("d", "partly_car"), suspect("c", "car"), suspect("b", "bike"), suspect("a", "longboard"), suspect("e", "bike")];
  assert.deepEqual(byHint(groups({ suspects }, none)), [["longboard", "a"], ["bike", "be"], ["car", "c"], ["partly_car", "d"]]);
  assert.deepEqual(byHint(groups({ suspects: [suspect("c", "car")] }, none)), [["longboard", ""], ["car", "c"]]);
});

test("a group knows which of its tours are to be changed; those without a tick stay untouched", () => {
  const suspects = [suspect("a", "longboard"), suspect("b", "longboard"), suspect("c", "bike"), suspect("d", "car")];
  const [longboard, bike, car] = groups({ suspects }, new Set(["b"]));
  assert.deepEqual(longboard.ticked, ["a"]);
  assert.deepEqual(longboard.rows.map((row) => row.ticked), [true, false]);
  assert.deepEqual(bike.ticked, ["c"]);
  // Nothing is to be ticked where nothing can be changed.
  assert.deepEqual(car.ticked, []);
  assert.deepEqual(car.rows.map((row) => row.ticked), [null]);
});

test("ticks are set from the start, except for longboard tours stored as rides", () => {
  const after = [suspect("a", "longboard"), suspect("b", "longboard", "bike"), suspect("c", "longboard", "other"), suspect("d", "bike")];
  assert.deepEqual([...keepTicks(new Map(), after)], ["b"]);
});

test("what the user ticked or took away stays, also for a tour that was gone meanwhile", () => {
  const before = new Map([["longboard", "a", false], ["longboard", "b", true]].map(([hint, id, on]) => [tickKey({ hint, id }), on]));
  const [a, b, c] = [suspect("a", "longboard"), suspect("b", "longboard", "bike"), suspect("c", "longboard", "bike")];
  assert.deepEqual([...keepTicks(before, [a, b, c])], ["a", "c"]);
  assert.deepEqual([...keepTicks(before, [c])], ["c"]);
  assert.deepEqual([...keepTicks(before, [a, b, c])], ["a", "c"]);
});

test("a tour that comes to another group has the tick of that group", () => {
  // Unticked as a ride, before the date of the longboard was given; and the other way round.
  const before = new Map([[tickKey({ hint: "bike", id: "a" }), false], [tickKey({ hint: "bike", id: "b" }), true]]);
  const [a, b] = [suspect("a", "longboard"), suspect("b", "longboard", "bike")];
  assert.deepEqual([...keepTicks(before, [a, b])], ["b"]);
  // Back again, it is as the user left it.
  assert.deepEqual([...keepTicks(before, [suspect("a", "bike"), b])], ["a", "b"]);
});

test("a row says its sport and what is odd about it", () => {
  assert.equal(rowFacts(suspect("a", "longboard")), "Wandern · flach, meist 13 km/h");
  assert.equal(rowFacts(suspect("a", "longboard", "other", { median_kmh: 12.5 })), "Keine Angabe · flach, meist 13 km/h");
  assert.equal(rowFacts(suspect("a", "bike", "hike", { median_kmh: 21.6 })), "Wandern · meist 22 km/h");
  const drive = { distance_m: 180_200, car_m: 159_900 };
  assert.equal(rowFacts(suspect("a", "car", "bike", drive)), "Rad · 160 von 180 km schneller als 60 km/h");
  const part = { distance_m: 17_100, car_m: 4_240 };
  assert.equal(rowFacts(suspect("a", "partly_car", "ski_tour", part)), "Skitour · 4,2 von 17 km schneller als 60 km/h");
});

test("kilometres have a decimal below 10 km only", () => {
  assert.deepEqual([1000, 4_240, 9_940, 9_960, 10_000, 12_600, 1_234_000].map(kilometres), ["1,0", "4,2", "9,9", "10", "10", "13", "1.234"]);
});

test("titles, buttons and sums, none, one and many", () => {
  assert.deepEqual([0, 1, 22].map((n) => groupTitle("longboard", n)), ["Vielleicht Longboard", "Vielleicht Longboard (1)", "Vielleicht Longboard (22)"]);
  assert.equal(groupTitle("bike", 2), "Vielleicht Rad (2)");
  assert.equal(groupTitle("car", 1), "Vielleicht Auto (1)");
  assert.equal(groupTitle("partly_car", 3), "Ein Stück mit dem Auto? (3)");
  assert.deepEqual([0, 1, 22].map((n) => changeText("longboard", n)), ["Zu Longboard ändern", "1 zu Longboard ändern", "22 zu Longboard ändern"]);
  assert.deepEqual([0, 1, 8].map((n) => changeText("bike", n)), ["Zu Rad ändern", "1 zu Rad ändern", "8 zu Rad ändern"]);
  assert.deepEqual([0, 1, 429, 1429].map(checkedLine), ["Geprüft: 0 Touren", "Geprüft: 1 Tour", "Geprüft: 429 Touren", "Geprüft: 1.429 Touren"]);
  assert.deepEqual([0, 1, 3].map(waitingLine), ["", "1 Tour ist noch nicht auf diesem Rechner", "3 Touren sind noch nicht auf diesem Rechner"]);
});

test("the date is taken only as a whole real day from 2000 until today", () => {
  const today = "2026-12-31";
  const given = (value, half = false) => dayGiven(value, half, today);
  assert.deepEqual(given("2026-06-01"), { day: "2026-06-01" });
  assert.deepEqual(given("2000-01-01"), { day: "2000-01-01" });
  assert.deepEqual(given(today), { day: today });
  // Emptied: no date. Half typed, it is empty as well.
  assert.deepEqual(given(""), { day: null });
  assert.deepEqual(given("", true), { wrong: "tours.check.since.invalid" });
  for (const value of ["1999-12-31", "0202-06-01", "2026-02-30", "2026-13-01", "20266-01-01", "gestern"]) {
    assert.deepEqual(given(value), { wrong: "tours.check.since.invalid" }, value);
  }
  assert.deepEqual(given("2027-01-01"), { wrong: "tours.check.since.future" });
});

test("below the date stands why there are no longboard tours", () => {
  const note = (since, reckoned, busy = false, rows = 0) => dateNote({ rows, since, reckoned, busy });
  assert.equal(note(null, null), "Ohne Datum sucht Base nicht nach Longboard-Touren.");
  assert.equal(note("2026-06-01", "2026-06-01"), "Keine gefunden");
  // Reckoned again with the same date: what was found still holds.
  assert.equal(note("2026-06-01", "2026-06-01", true), "Keine gefunden");
  assert.equal(note("2026-06-01", null, true), "Touren werden geprüft …");
  // That check failed.
  assert.equal(note("2026-06-01", null), "");
  assert.equal(note("2026-06-01", "2026-06-01", false, 3), "");
  assert.equal(note(null, "2026-06-01", true, 3), "");
  // The first check failed: whether there is a date is not known.
  assert.equal(note(undefined, null), "");
  assert.equal(note(undefined, null, true), "");
});

test("a row taken away stays away until a check begun afterwards is shown", () => {
  const gone = new Gone();
  const first = gone.begin();
  gone.hide("a");
  gone.known(first);
  assert.ok(gone.has("a"), "the check did not know it");
  const second = gone.begin();
  gone.stored("a");
  gone.known(second);
  assert.ok(gone.has("a"), "it may have looked at the tour before");
  gone.known(gone.begin());
  assert.ok(!gone.has("a"));
});

test("a row whose storing failed comes back, also after a check", () => {
  const gone = new Gone();
  gone.hide("a");
  gone.known(gone.begin());
  assert.ok(gone.has("a"), "it is still being stored");
  gone.back("a");
  assert.ok(!gone.has("a"));
});

test("only the number, the sport and the points of the tours ask for another check", () => {
  const item = (id, more = {}, activities = ["hike"]) => ({
    record: { id, name: "Runde", activity: "hike", started_at_ms: 1, ended_at_ms: 2, stats: { distance_m: 5, max_speed_mps: 1 }, updated_at_ms: 1, ...more },
    activities,
    flight: null,
  });
  const key = (items, states = {}) => toursKey(items, states);
  const before = key([item("a"), item("b")]);
  assert.equal(key([item("b"), item("a", { name: "Anders", updated_at_ms: 9 })], { a: "synced", b: "waiting" }), before);
  assert.equal(key([item("a"), item("b"), item("f", { activity: "flight" })]), before);
  assert.notEqual(key([item("a")]), before);
  assert.notEqual(key([item("a"), item("b", { activity: "bike" })]), before);
  assert.notEqual(key([item("a"), item("b", {}, ["hike", "bike"])]), before);
  assert.notEqual(key([item("a"), item("b", { stats: { distance_m: 6 } })]), before);
  assert.notEqual(key([item("a"), item("b")], { b: "incomplete" }), before);
});

test("the second click of a double click meets nothing after a row went", () => {
  const away = new ClickedAway();
  assert.ok(!away.meets(1, 1000));
  assert.ok(!away.meets(2, 1000), "nothing went");
  away.gone(1000);
  assert.ok(away.meets(2, 1200));
  assert.ok(away.meets(3, 1500), "nor does the third");
  // A click of its own counts at once, also one with a key (0).
  assert.ok(!away.meets(1, 1200));
  assert.ok(!away.meets(0, 1200));
  // Who goes on clicking without a pause means it.
  assert.ok(!away.meets(4, 1800));
});
