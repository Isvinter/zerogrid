import test from "node:test";
import assert from "node:assert/strict";

// The pure parts of the replay bar live in replay-logic.ts: replay-bar.ts needs
// MapLibre and the DOM, which Node cannot load.
const { endsOf, blocked, valueLine, nearestIndex } = await import("../src/replay-logic.ts");

/** A recording as the flight detail has it. */
function recording(over = {}) {
  return {
    id: "r",
    label: "Sky",
    active: true,
    start_ms: 1_000_000,
    end_ms: 2_000_000,
    first_ms: 900_000,
    last_ms: 2_010_000,
    corrected: false,
    note: "no_takeoff",
    damaged: 0,
    ...over,
  };
}

function detail(recordings) {
  return { data: { start_ms: 1_000_000, end_ms: 2_000_000 }, recordings };
}

test("endsOf takes the times of the flight", () => {
  const ends = endsOf(detail([recording()]));
  assert.equal(ends.startMs, 1_000_000);
  assert.equal(ends.endMs, 2_000_000);
});

test("endsOf: a detected takeoff stands on the ground", () => {
  const ends = endsOf(detail([recording({ note: "detected" })]));
  assert.equal(ends.startGrounded, true);
  assert.equal(ends.endGrounded, true);
});

test("endsOf: no takeoff found and not corrected is no ground at the start", () => {
  assert.equal(endsOf(detail([recording({ note: "no_takeoff" })])).startGrounded, false);
});

test("endsOf: set by hand, both ends stand on the ground", () => {
  const ends = endsOf(detail([recording({ corrected: true, end_ms: 2_010_000 })]));
  assert.deepEqual([ends.startGrounded, ends.endGrounded], [true, true]);
});

test("endsOf: the landing counts only more than 5 s before the end of the file", () => {
  assert.equal(endsOf(detail([recording({ end_ms: 2_010_000 - 5001 })])).endGrounded, true);
  assert.equal(endsOf(detail([recording({ end_ms: 2_010_000 - 5000 })])).endGrounded, false);
});

test("endsOf: only the active recording counts", () => {
  const ends = endsOf(detail([recording({ active: false, note: "detected", corrected: true })]));
  assert.deepEqual([ends.startGrounded, ends.endGrounded], [false, false]);
  const none = endsOf(detail([]));
  assert.deepEqual([none.startGrounded, none.endGrounded], [false, false]);
});

const point = (lon, lat, ele) => ({ time_ms: 0, lon, lat, ele });
const inside = { bounds: [10, 46, 12, 48], hasDem: true };

test("blocked: no altitude at all", () => {
  assert.equal(blocked([point(11, 47, null), point(11, 47, null)], inside), "no_altitude");
});

test("blocked: no terrain below the flight", () => {
  const profile = [point(11, 47, 1000)];
  assert.equal(blocked(profile, { ...inside, hasDem: false }), "no_terrain");
  assert.equal(blocked(profile, { bounds: null, hasDem: true }), "no_terrain");
  assert.equal(blocked([point(13, 47, 1000), point(11, 45, 900)], inside), "no_terrain");
});

test("blocked: one point inside with elevation data is enough", () => {
  assert.equal(blocked([point(13, 47, 1000), point(11, 47, 900)], inside), null);
});

const WORDS = {
  locale: "de",
  agl: (value) => `${value} über Grund`,
  aglAbout: (value) => `ca. ${value} über Grund`,
  aglNone: "– über Grund",
};

function state(over = {}, moment = {}) {
  return {
    ms: 0,
    durationMs: 60_000,
    playing: false,
    speed: 10,
    camera: "follow",
    aligned: false,
    moment: {
      t: new Date(2026, 6, 1, 11, 1, 59).getTime(),
      lon: 11,
      lat: 47,
      ele: 1085,
      shown: 1080,
      agl: 312,
      climb: -1.6,
      speedMps: 28 / 3.6,
      ...moment,
    },
    ...over,
  };
}

test("valueLine shows time, height, height above ground, climb and speed", () => {
  assert.equal(valueLine(state(), WORDS), "11:01:59 · 1.085 m · 312 m über Grund · −1,6 m/s · 28 km/h");
});

test("valueLine: approximate height above ground only when aligned", () => {
  assert.match(valueLine(state({ aligned: true }), WORDS), /· ca\. 312 m über Grund ·/);
  assert.doesNotMatch(valueLine(state({ aligned: false }), WORDS), /ca\. /);
});

test("valueLine: without ground a dash", () => {
  assert.match(valueLine(state({ aligned: true }, { agl: null }), WORDS), /· – über Grund ·/);
});

test("valueLine: sink with the real minus sign, climb with a plus", () => {
  assert.match(valueLine(state({}, { climb: -2.04 }), WORDS), /· −2,0 m\/s ·/);
  assert.doesNotMatch(valueLine(state({}, { climb: -2.04 }), WORDS), /-/);
  assert.match(valueLine(state({}, { climb: 1.5 }), WORDS), /· \+1,5 m\/s ·/);
});

test("nearestIndex finds the profile point nearest in time", () => {
  const profile = [0, 1000, 2000, 5000].map((time_ms) => ({ time_ms, lon: 0, lat: 0, ele: 0 }));
  assert.equal(nearestIndex(profile, -50), 0);
  assert.equal(nearestIndex(profile, 1400), 1);
  assert.equal(nearestIndex(profile, 1600), 2);
  assert.equal(nearestIndex(profile, 3600), 3);
  assert.equal(nearestIndex(profile, 9000), 3);
  assert.equal(nearestIndex([], 9000), -1);
});
