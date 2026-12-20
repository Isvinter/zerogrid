import test from "node:test";
import assert from "node:assert/strict";

const { SPEEDS, DEFAULT_SPEED, prepare, momentAt, climbColor, ribbon, STRIDE } = await import(
  "../../../../ui-shared/replay/replay-core.js"
);

/** n points, one every stepMs; make(i) gives the fields beyond t. */
function line(n, stepMs, make = () => ({})) {
  return Array.from({ length: n }, (_, i) => ({
    t: i * stepMs,
    lon: 13,
    lat: 47,
    ele: 1000,
    ground: null,
    ...make(i),
  }));
}
const none = { startMs: 0, endMs: 0, startGrounded: false, endGrounded: false };
const near = (a, b, eps = 1e-9) => assert.ok(Math.abs(a - b) <= eps, `${a} vs ${b}`);

test("constants", () => {
  assert.deepEqual(SPEEDS, [1, 5, 10, 30, 60, 120]);
  assert.equal(DEFAULT_SPEED, 10);
  assert.equal(STRIDE, 12);
});

test("prepare needs two timed points with an altitude", () => {
  assert.equal(prepare([], none), null);
  assert.equal(prepare(line(1, 1000), none), null);
  assert.equal(prepare(line(2, 1000, () => ({ ele: null })), none), null);
});

test("a missing altitude takes the one before, a leading one the first known", () => {
  const eles = [null, 1000, null, 1010];
  const f = prepare(line(4, 1000, (i) => ({ ele: eles[i] })), none);
  assert.deepEqual(f.fixes.map((x) => x.ele), [1000, 1000, 1000, 1010]);
});

test("points whose time does not rise are dropped", () => {
  const times = [0, 1000, 1000, 500, 2000];
  const f = prepare(line(5, 0, (i) => ({ t: times[i] })), none);
  assert.deepEqual(f.fixes.map((x) => x.t), [0, 1000, 2000]);
});

const grounded = (n, g0, gN, ends) =>
  prepare(
    line(n, 60_000, (i) => ({
      ele: 1040,
      ground: i === 0 ? g0 : i === n - 1 ? gN : null,
    })),
    { startMs: 0, endMs: (n - 1) * 60_000, startGrounded: true, endGrounded: true, ...ends },
  );

test("both ends on the ground: the offset is mixed over time", () => {
  const f = grounded(11, 1000, 1020, {});
  assert.equal(f.aligned, true);
  assert.equal(f.fixes[0].shown, 1000);
  assert.equal(f.fixes[10].shown, 1020);
  assert.equal(f.fixes[5].shown, 1010);
  assert.equal(f.fixes[5].ele, 1040);
});

test("one end on the ground: its offset holds for the whole flight", () => {
  const f = grounded(11, 1000, 1000, { endGrounded: false });
  assert.equal(f.aligned, true);
  for (const x of f.fixes) assert.equal(x.shown, x.ele - 40);
});

test("no end on the ground, or more than 150 m off: nothing is aligned", () => {
  const f = grounded(11, 1000, 1020, { startGrounded: false, endGrounded: false });
  assert.equal(f.aligned, false);
  for (const x of f.fixes) assert.equal(x.shown, x.ele);
  const g = grounded(11, 889, 1020, {});
  assert.equal(g.aligned, true);
  // start is 151 m off and ignored, only the end offset (20 m) counts
  for (const x of g.fixes) assert.equal(x.shown, x.ele - 20);
});

test("the measuring times are clamped into the recording", () => {
  const f = grounded(11, 1000, 1020, { startMs: -50_000, endMs: 9_999_999 });
  assert.equal(f.fixes[0].shown, 1000);
  assert.equal(f.fixes[10].shown, 1020);
});

test("a point below the ground is lifted to 2 m above it", () => {
  const f = prepare(line(3, 1000, () => ({ ele: 990, ground: 1000 })), none);
  assert.equal(f.aligned, false);
  assert.equal(f.fixes[1].ele, 990);
  assert.equal(f.fixes[1].shown, 1002);
  assert.equal(momentAt(f, 1000).agl, 0);
});

test("an aligned fix still below its ground is lifted to 2 m above it", () => {
  const f = grounded(11, 1000, 1000, {});
  assert.equal(f.aligned, true);
  // aligned height here is 1040 - 40 = 1000; make ground 1010 mid-flight
  const g = prepare(
    line(11, 60_000, (i) => ({ ele: 1040, ground: i === 0 || i === 10 ? 1000 : i === 5 ? 1010 : null })),
    { startMs: 0, endMs: 600_000, startGrounded: true, endGrounded: true },
  );
  assert.equal(g.fixes[5].shown, 1012);
  assert.equal(momentAt(g, 300_000).agl, 0);
});

test("unknown ground gives no height above ground", () => {
  const f = prepare(line(3, 1000), none);
  assert.equal(momentAt(f, 1000).agl, null);
  assert.equal(f.fixes[1].shown, f.fixes[1].ele);
});

test("a gap is a step of more than 30 s", () => {
  const a = prepare(line(3, 30_000), none);
  assert.deepEqual(a.fixes.map((x) => x.gap), [false, false, false]);
  const b = prepare(line(3, 30_001), none);
  assert.deepEqual(b.fixes.map((x) => x.gap), [false, true, true]);
});

test("climb is the change of altitude over 4 s", () => {
  const f = prepare(line(10, 1000, (i) => ({ ele: 1000 + 2 * i })), none);
  assert.equal(f.fixes[0].climb, 0);
  near(f.fixes[1].climb, 2);
  near(f.fixes[2].climb, 2);
  for (let i = 4; i < 10; i++) near(f.fixes[i].climb, 2);
});

test("momentAt mixes between two fixes and clamps", () => {
  const f = prepare(
    [
      { t: 0, lon: 13, lat: 47, ele: 1000, ground: null },
      { t: 10_000, lon: 13.2, lat: 47.2, ele: 1100, ground: null },
    ],
    none,
  );
  const m = momentAt(f, 5000);
  near(m.lon, 13.1); near(m.lat, 47.1); near(m.ele, 1050); near(m.shown, 1050);
  assert.equal(momentAt(f, -5).lon, 13);
  assert.equal(momentAt(f, f.durationMs + 5).lon, 13.2);
  assert.equal(momentAt(f, NaN).lon, 13);
});

test("speed over ground over 4 s", () => {
  const f = prepare(line(20, 1000, (i) => ({ lat: 47 + (10 * i) / 111_320 })), none);
  const v = momentAt(f, 10_000).speedMps;
  assert.ok(v > 9.9 && v < 10.1, String(v));
});

test("climbColor runs from blue over neutral to red and is clamped", () => {
  assert.deepEqual(climbColor(-3), [0.13, 0.4, 0.85]);
  assert.deepEqual(climbColor(0), [0.95, 0.95, 0.92]);
  assert.deepEqual(climbColor(3), [0.86, 0.15, 0.12]);
  assert.deepEqual(climbColor(-9), climbColor(-3));
  const mid = climbColor(1.5);
  [0.95, 0.95, 0.92].forEach((n, k) => near(mid[k], (n + [0.86, 0.15, 0.12][k]) / 2));
});

test("ribbon has six vertices of 12 numbers per segment", () => {
  const f = prepare(line(3, 1000, (i) => ({ ele: 1000 + 3 * i * 4 })), none);
  const proj = (fix) => [fix.lon, fix.lat, fix.shown];
  const r = ribbon(f.fixes, proj);
  assert.equal(r.length, 2 * 6 * 12);
  // first vertex: at fix 0, other end fix 1, side +1, time 0, colour of fix 0, no gap
  assert.deepEqual([...r.slice(0, 3)], proj(f.fixes[0]));
  assert.deepEqual([...r.slice(3, 6)], proj(f.fixes[1]));
  assert.equal(r[6], 1);
  assert.equal(r[7], 0);
  climbColor(f.fixes[0].climb).forEach((c, k) => near(r[8 + k], c, 1e-6));
  assert.equal(r[11], 0);
  // third vertex sits at fix 1: time 1 s, side +1
  assert.equal(r[2 * 12 + 7], 1);
  assert.equal(r[2 * 12 + 6], 1);
  assert.deepEqual([...r.slice(2 * 12, 2 * 12 + 3)], proj(f.fixes[1]));
  assert.equal(ribbon([f.fixes[0]], proj).length, 0);
});

test("ribbon marks a gap on the segment", () => {
  const f = prepare(line(3, 40_000), none);
  const r = ribbon(f.fixes, (x) => [x.lon, x.lat, x.shown]);
  assert.equal(r[11], 1);
});

test("a long flight is prepared without an error", () => {
  const t0 = Date.now();
  const f = prepare(line(28_800, 1000, (i) => ({ ele: 1000 + (i % 100) })), none);
  const r = ribbon(f.fixes, (x) => [x.lon, x.lat, x.shown]);
  assert.equal(r.length, 28_799 * 72);
  assert.ok(Date.now() - t0 < 2000);
});

test("climb and speed do not look back across a gap, and are 0 inside it", () => {
  // 1 s steps up to 10 s, a gap of 40 s, then 1 s steps again; far higher and elsewhere after the gap.
  const times = [...Array.from({ length: 11 }, (_, i) => i * 1000), ...Array.from({ length: 10 }, (_, i) => 50_000 + i * 1000)];
  const f = prepare(
    times.map((t, i) => {
      const after = i > 10;
      const s = after ? (t - 50_000) / 1000 : 0;
      return { t, lon: 13, lat: 47 + (after ? 0.01 + (5 * s) / 111_320 : 0), ele: after ? 1500 + 2 * s : 1000, ground: null };
    }),
    none,
  );
  assert.equal(f.fixes[11].gap, true);
  assert.equal(f.fixes[11].climb, 0);
  near(f.fixes[12].climb, 2);
  near(f.fixes[15].climb, 2);
  const inGap = momentAt(f, 30_000);
  assert.equal(inGap.climb, 0);
  assert.equal(inGap.speedMps, 0);
  const after = momentAt(f, 52_000);
  near(after.climb, 2);
  assert.ok(after.speedMps > 4.9 && after.speedMps < 5.1, String(after.speedMps));
});
