import test from "node:test";
import assert from "node:assert/strict";

const { ageText, stale, labelsAbove, runningBegin } = await import("../src/live-logic.ts");

const S = 1000;
const MIN = 60 * S;
const now = 1_800_000_000_000;

test("ageText counts whole minutes, then hours", () => {
  assert.equal(ageText(now, now), "gerade eben");
  assert.equal(ageText(now - 59 * S, now), "gerade eben");
  assert.equal(ageText(now - 60 * S + 1, now), "gerade eben");
  assert.equal(ageText(now - 60 * S, now), "vor 1 min");
  assert.equal(ageText(now - 4 * MIN - 59 * S, now), "vor 4 min");
  assert.equal(ageText(now - 59 * MIN, now), "vor 59 min");
  assert.equal(ageText(now - 60 * MIN, now), "vor 1 h");
  assert.equal(ageText(now - 65 * MIN, now), "vor 1 h 5 min");
  assert.equal(ageText(now - 125 * MIN, now), "vor 2 h 5 min");
});

test("a position from the future is new", () => {
  assert.equal(ageText(now + 10 * MIN, now), "gerade eben");
  assert.equal(stale(now + 10 * MIN, now), false);
});

test("stale begins at five minutes", () => {
  assert.equal(stale(now - (4 * MIN + 59 * S), now), false);
  assert.equal(stale(now - 5 * MIN, now), true);
});

test("of two people close together the northern one has the label above", () => {
  const mark = (x, y, width = 100) => ({ x, y, width });
  assert.deepEqual(labelsAbove([]), []);
  assert.deepEqual(labelsAbove([mark(100, 100)]), [false]);
  // In either order.
  assert.deepEqual(labelsAbove([mark(100, 100), mark(118, 124)]), [true, false]);
  assert.deepEqual(labelsAbove([mark(118, 124), mark(100, 100)]), [false, true]);
  // Side by side: only as far as the labels reach.
  assert.deepEqual(labelsAbove([mark(100, 100), mark(190, 100)]), [true, false]);
  assert.deepEqual(labelsAbove([mark(100, 100), mark(210, 100)]), [false, false]);
  // The dot of the southern one is clear of the label of the northern one.
  assert.deepEqual(labelsAbove([mark(100, 100), mark(100, 160)]), [false, false]);
  // At the same place exactly one of them moves.
  assert.deepEqual(labelsAbove([mark(100, 100), mark(100, 100)]), [true, false]);
});

const message = (id, from_me, attachment) => ({ id, from_me, attachment });
const begin = (running, until_ms = null) => ({ kind: "live", begins: true, until_ms, running });
const end = { kind: "live", begins: false, until_ms: null, running: false };

test("runningBegin finds what the other sends now", () => {
  assert.equal(runningBegin([], now), null);
  assert.equal(runningBegin([message("a", false, null)], now), null);
  assert.deepEqual(runningBegin([message("a", false, begin(true))], now), begin(true));
  const until = begin(true, now + MIN);
  assert.deepEqual(runningBegin([message("a", false, until), message("b", false, null)], now), until);
  // Over since the conversation was read, ended, or one's own.
  assert.equal(runningBegin([message("a", false, begin(true, now))], now), null);
  assert.equal(runningBegin([message("a", false, begin(false)), message("b", false, end)], now), null);
  assert.equal(runningBegin([message("a", true, begin(true))], now), null);
});
